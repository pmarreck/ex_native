//! The modules the evaluator can call: their definitions as expansion
//! leaves them, read from the `{:elixir_v1, info, specs}` payload Elixir
//! writes in a module's debug info and ExNative's expander produces.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::rc::Rc;

use exnative_syntax::term::{Integer, Term};

use crate::eval::Frame;
use crate::value::{Bindings, Value};
use crate::{Evaluated, Origin, Stop, error, unsupported};

/// How deep calls of interpreted functions may nest: the interpreter
/// recurses as the code does, on the compiler's own stack.
const MAX_DEPTH: usize = 2_000;

/// A clause of a definition: its argument patterns, its guards (any one
/// true lets it run) and its body.
#[derive(Debug)]
pub struct Clause {
    pub args: Vec<Term>,
    pub guards: Vec<Term>,
    pub body: Term,
}

/// A definition: whether code outside its module may call it (`def`),
/// only its own module's code (`defp`), or none, as a macro's (`defmacro`,
/// `defmacrop`), which expansion has run already; and its clauses.
#[derive(Debug)]
pub struct Definition {
    pub public: bool,
    pub callable: bool,
    pub clauses: Vec<Clause>,
}

/// The modules loaded, by name, each with its definitions by name and
/// arity.
#[derive(Debug, Default)]
pub struct Program {
    modules: BTreeMap<String, BTreeMap<(String, usize), Definition>>,
    depth: Cell<usize>,
    host: Option<Rc<dyn Host>>,
}

/// What the code around the evaluator answers: the calls a module's body
/// makes to `Module`'s functions on the module being defined, while it
/// runs.
pub trait Host: std::fmt::Debug {
    /// `module.function(args)`, or `None` for a call the host does not
    /// answer.
    fn call(&self, module: &str, function: &str, args: &[Value]) -> Option<Evaluated<Value>>;
}

impl Program {
    pub fn new() -> Self {
        Self::default()
    }

    /// The program, with `host` answering the calls it answers.
    pub fn with_host(mut self, host: Rc<dyn Host>) -> Self {
        self.host = Some(host);
        self
    }

    /// The host's answer to `module.function(args)`, if it gives one.
    pub(crate) fn host_call(
        &self,
        module: &str,
        function: &str,
        args: &[Value],
    ) -> Option<Evaluated<Value>> {
        self.host.as_ref()?.call(module, function, args)
    }

    /// Loads `module` from its payload, `{:elixir_v1, info, specs}`.
    pub fn load(&mut self, module: &str, payload: &Term) -> Evaluated<()> {
        let Term::Tuple(parts) = payload else {
            return unsupported("a payload that is not {:elixir_v1, info, specs}");
        };
        let Some(Term::Map(info)) = parts.get(1) else {
            return unsupported("a payload without its info map");
        };
        let Some((_, Term::List { items, tail: None })) = info
            .iter()
            .find(|(key, _)| matches!(key, Term::Atom(name) if name == "definitions"))
        else {
            return unsupported("a payload without its definitions");
        };
        let mut definitions = BTreeMap::new();
        for definition in items {
            let (name, arity, definition) = definition_parts(definition)?;
            definitions.insert((name, arity), definition);
        }
        self.modules.insert(module.to_owned(), definitions);
        Ok(())
    }

    /// Whether `module` is loaded.
    pub fn has(&self, module: &str) -> bool {
        self.modules.contains_key(module)
    }

    /// Calls `module.function(args)`: the first clause whose patterns
    /// match and one of whose guards holds runs; with none, the call
    /// raises `function_clause`, and a function the module does not
    /// define, or a private one called from outside it (`local` false),
    /// raises `undef`.
    pub fn call(
        &self,
        module: &str,
        function: &str,
        args: Vec<Value>,
        local: bool,
    ) -> Evaluated<Value> {
        let Some(definitions) = self.modules.get(module) else {
            return unsupported(format!(
                "a call to {module}.{function}/{}, a module not loaded",
                args.len()
            ));
        };
        let origin = || Origin::Function {
            module: module.to_owned(),
            function: function.to_owned(),
            arity: args.len(),
        };
        let clauses = match definitions.get(&(function.to_owned(), args.len())) {
            Some(definition) if definition.callable && (local || definition.public) => {
                &definition.clauses
            }
            _ => return raise(Value::atom("undef"), origin()),
        };
        let depth = self.depth.get();
        if depth >= MAX_DEPTH {
            return unsupported(format!("calls nested more than {MAX_DEPTH} deep"));
        }
        self.depth.set(depth + 1);
        let result = self.run_clauses(module, clauses, &args);
        self.depth.set(depth);
        match result {
            Err(Stop::Raised {
                reason,
                origin: None,
                ..
            }) if is_atom(&reason, "function_clause") => raise(reason, origin()),
            other => other,
        }
    }

    fn run_clauses(&self, module: &str, clauses: &[Clause], args: &[Value]) -> Evaluated<Value> {
        for clause in clauses {
            let mut frame = Frame::new(self, module, Bindings::new());
            if !frame.match_all(&clause.args, args)? {
                continue;
            }
            if !clause.guards.is_empty() && !frame.any_guard(&clause.guards)? {
                continue;
            }
            return frame.expr(&clause.body);
        }
        error(Value::atom("function_clause"))
    }
}

fn is_atom(value: &Value, name: &str) -> bool {
    matches!(value, Value::Atom(atom) if atom == name)
}

/// An error raised by a call, from that call.
fn raise<T>(reason: Value, origin: Origin) -> Evaluated<T> {
    Err(Stop::Raised {
        class: crate::Class::Error,
        reason,
        origin: Some(origin),
    })
}

/// `{{name, arity}, kind, meta, clauses}`, each clause `{meta, args,
/// guards, body}`.
fn definition_parts(definition: &Term) -> Evaluated<(String, usize, Definition)> {
    let shape = || unsupported("a definition of another shape");
    let Term::Tuple(parts) = definition else {
        return shape();
    };
    let [
        Term::Tuple(key),
        Term::Atom(kind),
        _meta,
        Term::List { items, tail: None },
    ] = parts.as_slice()
    else {
        return shape();
    };
    let [Term::Atom(name), Term::Integer(Integer::Small(arity))] = key.as_slice() else {
        return shape();
    };
    let mut clauses = Vec::with_capacity(items.len());
    for clause in items {
        let Term::Tuple(clause) = clause else {
            return shape();
        };
        let [
            _meta,
            Term::List {
                items: args,
                tail: None,
            },
            Term::List {
                items: guards,
                tail: None,
            },
            body,
        ] = clause.as_slice()
        else {
            return shape();
        };
        clauses.push(Clause {
            args: args.clone(),
            guards: guards.clone(),
            body: body.clone(),
        });
    }
    let arity =
        usize::try_from(*arity).map_err(|_| crate::Stop::Unsupported("a negative arity".into()))?;
    let (public, callable) = match kind.as_str() {
        "def" => (true, true),
        "defp" => (false, true),
        "defmacro" => (true, false),
        "defmacrop" => (false, false),
        other => return unsupported(format!("a definition of kind {other}")),
    };
    let definition = Definition {
        public,
        callable,
        clauses,
    };
    Ok((name.clone(), arity, definition))
}
