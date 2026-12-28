//! ExNative's own compile-time evaluator (docs/plan_context/native-evaluator.md):
//! an interpreter over expanded Elixir code, which runs what Elixir runs
//! while it compiles. It takes expanded code as data, the definitions of
//! each module as ExNative's expander leaves them, and computes values or
//! raises what the code raises, as Erlang classes and reasons. What it does
//! not run yet stops it with the reason, never with a guess.
//!
//! Written independently: it adapts neither OTP's `erl_eval` nor Elixir's
//! evaluation, and follows their documented behavior and what pinned
//! Elixir records for the same code (the `evaluatorComparison` check).

#![forbid(unsafe_code)]

mod ast;
pub mod behaviour;
pub mod bigint;
pub mod binaries;
mod binary_pattern;
pub mod bits;
mod comprehensions;
pub mod erlang;
mod eval;
mod exceptions;
mod half;
mod handlers;
mod kernel;
mod keyword;
mod lists;
mod maps;
pub mod order;
mod pattern;
pub mod program;
mod quote;
mod regex_escape;
pub mod value;
mod with;

pub use eval::join_under;
pub use program::{Host, Program};
pub use value::Value;

/// Match an expanded clause head without running its body. A caller
/// that must suspend at an import can continue in the resulting scope.
/// Bindings from a failed pattern or guard never escape the attempt.
pub fn match_head_in(
    program: &Program,
    module: &str,
    head: &[exnative_syntax::term::Term],
    args: &[Value],
    bindings: &value::Bindings,
) -> Evaluated<Option<value::Bindings>> {
    let (patterns, guard) = ast::head(head);
    let mut frame = eval::Frame::new(program, module, bindings.clone());
    if frame.match_all(patterns, args)? && frame.guard(guard)? {
        Ok(Some(frame.bindings))
    } else {
        Ok(None)
    }
}

/// Evaluates `expr`, expanded code, as code of `module` outside any of its
/// functions, such as its body, with no variable bound.
pub fn evaluate(
    program: &Program,
    module: &str,
    expr: &exnative_syntax::term::Term,
) -> Evaluated<Value> {
    evaluate_with_bindings(program, module, expr).map(|(value, _)| value)
}

/// Evaluate a fresh expression and retain its versioned variables for
/// a caller that needs its final binding, such as Code.eval_string.
pub fn evaluate_with_bindings(
    program: &Program,
    module: &str,
    expr: &exnative_syntax::term::Term,
) -> Evaluated<(Value, value::Bindings)> {
    let mut bindings = value::Bindings::new();
    let result = evaluate_in(program, module, expr, &mut bindings)?;
    Ok((result, bindings))
}

/// Continue in the same lexical scope across separately expanded
/// expressions, such as successive steps in a module's body.
pub fn evaluate_in(
    program: &Program,
    module: &str,
    expr: &exnative_syntax::term::Term,
    bindings: &mut value::Bindings,
) -> Evaluated<Value> {
    let mut frame = eval::Frame::new(program, module, std::mem::take(bindings));
    let result = frame.expr(expr);
    *bindings = frame.bindings;
    result
}

/// How an exception was raised.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    Error,
    Throw,
    Exit,
}

impl Class {
    pub fn name(self) -> &'static str {
        match self {
            Class::Error => "error",
            Class::Throw => "throw",
            Class::Exit => "exit",
        }
    }
}

/// Why evaluation stopped.
#[derive(Debug)]
pub enum Stop {
    /// The code raised: its class and reason, as Erlang raises them, and
    /// where an error came from, which `rescue` needs.
    Raised {
        class: Class,
        reason: Value,
        origin: Option<Origin>,
    },
    /// Code the evaluator does not run yet, and why.
    Unsupported(String),
}

pub type Evaluated<T> = Result<T, Stop>;

/// Where an error came from, as far as `rescue` needs it: Elixir fills
/// the fields of the exception it rescues from the top of the stacktrace.
#[derive(Clone, Debug)]
pub enum Origin {
    /// A function the evaluator runs natively, of `:erlang`, `:lists` or
    /// `:maps`, and the arguments it was called with.
    Bif {
        module: String,
        function: String,
        args: Vec<Value>,
    },
    /// A function of a loaded module that has no clause for its arguments,
    /// or that the module does not define.
    Function {
        module: String,
        function: String,
        arity: usize,
    },
}

/// `erlang:error(Reason)`.
pub fn error<T>(reason: Value) -> Evaluated<T> {
    Err(Stop::Raised {
        class: Class::Error,
        reason,
        origin: None,
    })
}

/// `erlang:error({Tag, Value})`.
pub fn error_with<T>(tag: &str, value: Value) -> Evaluated<T> {
    error(Value::tuple(vec![Value::atom(tag), value]))
}

pub fn unsupported<T>(why: impl Into<String>) -> Evaluated<T> {
    Err(Stop::Unsupported(why.into()))
}

/// Evaluate an ordered compiler map without inheriting the caller's
/// mutable host or macro environment. The supported mapper has no
/// externally observable effects, so its output depends only on the
/// input order. The isolated program cannot reenter a host callback.
pub fn compiler_map(
    program: &Program,
    module: &str,
    items: &Value,
    fun: &Value,
) -> Evaluated<Value> {
    let Value::List { items, tail: None } = items else {
        return unsupported("a compiler map over a non-list");
    };
    let isolated = Program::with_modules_of(program);
    let frame = eval::Frame::new(&isolated, module, value::Bindings::new());
    items
        .iter()
        .map(|item| frame.apply(fun.clone(), vec![item.clone()]))
        .collect::<Evaluated<Vec<_>>>()
        .map(Value::list)
}
