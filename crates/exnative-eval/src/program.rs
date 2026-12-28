//! The modules the evaluator can call: their definitions as expansion
//! leaves them, read from the `{:elixir_v1, info, specs}` payload Elixir
//! writes in a module's debug info and ExNative's expander produces.

mod attributes;
pub use attributes::ModuleInfo;

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use exnative_syntax::term::{Integer, Term};

use crate::ast::{atom, keyword, list, triple};
use crate::eval::{Frame, Step};
use crate::value::{Bindings, Value};
use crate::{Evaluated, Origin, Stop, unsupported};

/// How deep calls of interpreted functions may nest: the interpreter
/// recurses as the code does, on the compiler's own stack.
const MAX_DEPTH: usize = 2_000;
// Long scanners can make one call per character. Bound tail chains as
// well as nested calls so a nonterminating macro still gets a diagnostic.
const MAX_TAIL_CALLS: usize = 65_536;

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

impl Definition {
    fn kind(&self) -> &'static str {
        match (self.callable, self.public) {
            (true, true) => "def",
            (true, false) => "defp",
            (false, true) => "defmacro",
            (false, false) => "defmacrop",
        }
    }
}

#[derive(Debug)]
struct Module {
    functions: BTreeMap<(String, usize), Definition>,
    info: ModuleInfo,
}

/// The modules loaded, by name, each with its definitions by name and
/// arity.
#[derive(Debug, Default)]
pub struct Program {
    modules: BTreeMap<String, Rc<Module>>,
    lazy: Option<Rc<BTreeMap<String, Rc<Term>>>>,
    lazy_decoded: RefCell<BTreeMap<String, Rc<Module>>>,
    depth: Cell<usize>,
    host: Option<Rc<dyn Host>>,
    deterministic_map_order: bool,
    /// The environment of the call a running macro was called from, which
    /// its body reads as `__CALLER__`.
    caller: RefCell<Option<Caller>>,
}

/// A macro can reenter the expander with the caller's lexical environment.
/// Keep that callback scoped to the call, even for a cached program.
#[derive(Debug)]
struct Caller {
    env: CallerEnv,
    host: Option<Rc<dyn Host>>,
}

type CallerSnapshot = std::cell::LazyCell<Value, Box<dyn FnOnce() -> Value>>;

/// A macro and its expansion host see the same snapshot. Most macros
/// never inspect it, so leave large lexical tables unmaterialized.
#[derive(Clone, Debug)]
pub struct CallerEnv(Rc<CallerSnapshot>);

impl CallerEnv {
    pub fn new(build: impl FnOnce() -> Value + 'static) -> Self {
        Self(Rc::new(CallerSnapshot::new(Box::new(build))))
    }
}

impl From<Value> for CallerEnv {
    fn from(value: Value) -> Self {
        Self::new(move || value)
    }
}

impl std::ops::Deref for CallerEnv {
    type Target = Value;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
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
    /// Allow deterministic term-order map iteration regardless of size or
    /// key types during independent compilation (never used in BEAM oracle
    /// comparisons).
    pub fn with_deterministic_map_order(mut self, allow: bool) -> Self {
        self.deterministic_map_order = allow;
        self
    }

    pub(crate) fn deterministic_map_order(&self) -> bool {
        self.deterministic_map_order
    }

    pub fn new() -> Self {
        Self::default()
    }

    /// Share immutable definitions with a fresh program. Bindings,
    /// callbacks and recursion depth belong to each evaluation.
    pub fn with_modules_of(other: &Self) -> Self {
        Self {
            modules: other.modules.clone(),
            lazy: other.lazy.clone(),
            ..Self::default()
        }
    }

    /// Attach a shared map of compiled module payloads that decode on demand
    /// when first called. Explicitly loaded modules in `self.modules` take
    /// precedence over entries in `lazy`.
    pub fn with_lazy_modules(mut self, lazy: Rc<BTreeMap<String, Rc<Term>>>) -> Self {
        self.lazy = Some(lazy);
        self.lazy_decoded.borrow_mut().clear();
        self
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
        // Drop the borrow before calling out. The callback may run
        // another macro on this same program.
        let scoped = self.caller.borrow().as_ref().and_then(|c| c.host.clone());
        scoped
            .and_then(|host| host.call(module, function, args))
            .or_else(|| self.host.as_ref()?.call(module, function, args))
    }

    /// Loads `module` from its payload, `{:elixir_v1, info, specs}`.
    pub fn load(&mut self, module: &str, payload: &Term) -> Evaluated<()> {
        self.modules
            .insert(module.to_owned(), Rc::new(decode_payload(payload)?));
        Ok(())
    }

    fn resolve_module(&self, module: &str) -> Evaluated<Option<Rc<Module>>> {
        if let Some(definitions) = self.modules.get(module) {
            return Ok(Some(Rc::clone(definitions)));
        }
        if let Some(definitions) = self.lazy_decoded.borrow().get(module) {
            return Ok(Some(Rc::clone(definitions)));
        }
        let Some(payload) = self.lazy.as_ref().and_then(|map| map.get(module)) else {
            return Ok(None);
        };
        let decoded = Rc::new(decode_payload(payload)?);
        self.lazy_decoded
            .borrow_mut()
            .insert(module.to_owned(), Rc::clone(&decoded));
        Ok(Some(decoded))
    }

    /// Whether `module` is loaded.
    pub fn has(&self, module: &str) -> bool {
        self.modules.contains_key(module)
            || self
                .lazy
                .as_ref()
                .is_some_and(|map| map.contains_key(module))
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
        let Some(definitions) = self.resolve_module(module)? else {
            return unsupported(format!(
                "a call to {module}.{function}/{}, a module not loaded",
                args.len()
            ));
        };
        if !local && let Some(result) = definitions.info.query(module, function, &args) {
            return result;
        }
        let depth = self.depth.get();
        if depth >= MAX_DEPTH {
            return unsupported(format!("calls nested more than {MAX_DEPTH} deep"));
        }
        self.depth.set(depth + 1);
        let result = self.run_function(&definitions, module, function.to_owned(), args, local);
        self.depth.set(depth);
        result
    }

    fn run_function(
        &self,
        definitions: &Module,
        module: &str,
        mut function: String,
        mut args: Vec<Value>,
        mut local: bool,
    ) -> Evaluated<Value> {
        for _ in 0..=MAX_TAIL_CALLS {
            let origin = || Origin::Function {
                module: module.to_owned(),
                function: function.to_owned(),
                arity: args.len(),
            };
            let definition = match definitions
                .functions
                .get(&(function.to_owned(), args.len()))
            {
                Some(definition) if definition.callable && (local || definition.public) => {
                    definition
                }
                _ => return raise(Value::atom("undef"), origin()),
            };
            match self.run_clauses(module, &function, definition, &args, |frame, term| {
                frame.tail(term)
            }) {
                Ok(Step::Done(value)) => return Ok(value),
                Ok(Step::Local(next, values)) => {
                    function = next;
                    args = values;
                    local = true;
                }
                Err(Stop::Raised {
                    reason,
                    origin: None,
                    ..
                }) if is_atom(&reason, "function_clause") => return raise(reason, origin()),
                Err(other) => return Err(other),
            }
        }
        unsupported(format!(
            "more than {MAX_TAIL_CALLS} consecutive local tail calls"
        ))
    }

    /// Runs `module`'s macro `name` on `args`, the quoted code of a call's
    /// arguments, as the expander runs a macro where it is called: its
    /// first clause whose patterns match and one of whose guards holds,
    /// and with none, `function_clause`. Its body reads `caller`, the
    /// environment of the call, as `__CALLER__`.
    pub fn run_macro(
        &self,
        module: &str,
        name: &str,
        args: Vec<Value>,
        caller: impl Into<CallerEnv>,
        host: Option<Rc<dyn Host>>,
    ) -> Evaluated<Value> {
        let macro_clauses = self
            .modules
            .get(module)
            .and_then(|definitions| definitions.functions.get(&(name.to_owned(), args.len())))
            .filter(|definition| !definition.callable);
        let Some(definition) = macro_clauses else {
            return unsupported(format!(
                "the macro {module}.{name}/{}, which the program does not hold",
                args.len()
            ));
        };
        let depth = self.depth.get();
        if depth >= MAX_DEPTH {
            return unsupported(format!("calls nested more than {MAX_DEPTH} deep"));
        }
        self.depth.set(depth + 1);
        let outer = self.caller.replace(Some(Caller {
            env: caller.into(),
            host,
        }));
        let result = self.run_clauses(module, name, definition, &args, |frame, term| {
            frame.expr(term)
        });
        self.caller.replace(outer);
        self.depth.set(depth);
        result
    }

    /// An explicit super call is a local call to the private definition
    /// selected during expansion. A macro uses the existing caller, even
    /// if the super call is nested in a larger expression.
    pub(crate) fn call_previous(
        &self,
        module: &str,
        kind: &str,
        name: &str,
        args: Vec<Value>,
    ) -> Evaluated<Value> {
        if !self
            .modules
            .get(module)
            .and_then(|m| m.functions.get(&(name.to_owned(), args.len())))
            .is_some_and(|d| !d.public && d.kind() == kind)
        {
            return unsupported("a super call without its private implementation");
        }
        if kind == "defp" {
            self.call(module, name, args, true)
        } else {
            self.forward_macro(module, name, args)
        }
    }

    fn forward_macro(&self, module: &str, name: &str, args: Vec<Value>) -> Evaluated<Value> {
        let (caller, host) = {
            let current = self.caller.borrow();
            let Some(caller) = current.as_ref() else {
                return unsupported("a macro super call outside a macro call");
            };
            (caller.env.clone(), caller.host.clone())
        };
        self.run_macro(module, name, args, caller, host)
    }
    /// `__CALLER__`, in the body of a macro that runs.
    pub(crate) fn caller(&self) -> Evaluated<Value> {
        match &*self.caller.borrow() {
            Some(caller) => Ok((*caller.env).clone()),
            None => unsupported("__CALLER__ outside a macro that runs"),
        }
    }

    /// Whether `module` is loaded with a definition `name/arity`.
    pub(crate) fn defines(&self, module: &str, name: &str, arity: usize) -> bool {
        self.resolve_module(module)
            .ok()
            .flatten()
            .is_some_and(|definitions| {
                definitions
                    .functions
                    .contains_key(&(name.to_owned(), arity))
            })
    }

    /// A compiler-generated export on an OTP module without source definitions.
    pub(crate) fn run_generated(
        &self,
        module: &str,
        term: Term,
        args: &[Value],
    ) -> Evaluated<Value> {
        let (name, _, definition) = definition_parts(&term)?;
        self.run_clauses(module, &name, &definition, args, |frame, term| {
            frame.expr(term)
        })
    }

    fn run_clauses<T: From<Value>>(
        &self,
        module: &str,
        name: &str,
        definition: &Definition,
        args: &[Value],
        evaluate: impl FnOnce(&mut Frame<'_>, &Term) -> Evaluated<T>,
    ) -> Evaluated<T> {
        for clause in &definition.clauses {
            let mut frame = Frame::new(self, module, Bindings::new());
            if !frame.match_all(&clause.args, args)? {
                continue;
            }
            if !clause.guards.is_empty() && !frame.any_guard(&clause.guards)? {
                continue;
            }
            // Default-argument wrappers forward to the full definition. A
            // macro still receives syntax and retains its original caller.
            // Other super calls require overridable definitions.
            if let Some((head, meta, terms)) = triple(&clause.body)
                && atom(head) == Some("super")
                && keyword(meta, "default").and_then(atom) == Some("true")
                && let Some(Term::Tuple(target)) = keyword(meta, "super")
                && let [kind, function] = target.as_slice()
                && atom(function) == Some(name)
                && atom(kind) == Some(definition.kind())
                && let Some(terms) = list(terms)
                && terms.len() > args.len()
            {
                let supplied = terms
                    .iter()
                    .map(|term| frame.expr(term))
                    .collect::<Evaluated<Vec<_>>>()?;
                if definition.callable {
                    return self.call(module, name, supplied, true).map(T::from);
                }
                return self.forward_macro(module, name, supplied).map(T::from);
            }
            return evaluate(&mut frame, &clause.body);
        }
        // Keep the actual failing definition, even when reached through
        // a generated default clause or a helper called from a macro.
        raise(
            Value::atom("function_clause"),
            Origin::Function {
                module: module.to_owned(),
                function: name.to_owned(),
                arity: args.len(),
            },
        )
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
fn decode_payload(payload: &Term) -> Evaluated<Module> {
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
    let generated = parts
        .get(2)
        .and_then(crate::behaviour::Behaviour::from_specs)
        .map(|interface| interface.definition());
    for definition in items.iter().chain(generated.iter()) {
        let (name, arity, definition) = definition_parts(definition)?;
        definitions.insert((name, arity), definition);
    }
    let behaviours = info
        .iter()
        .find(|(key, _)| atom(key) == Some("attributes"))
        .and_then(|(_, attributes)| attributes::behaviour_names(attributes));
    Ok(Module {
        functions: definitions,
        info: behaviours.map_or(ModuleInfo::Unknown, ModuleInfo::Elixir),
    })
}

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::order::exactly_equal;

    /// A payload of the module `Elixir.M` whose definitions are
    /// `defmacro double(x)`, returning `{:*, [], [x, 2]}`, and
    /// `def double(x, y)`, returning `x`.
    fn payload() -> Term {
        let x = || {
            Term::call(
                Term::atom("x"),
                Term::keywords(vec![("version", Term::int(0))]),
                Term::atom("nil"),
            )
        };
        let y = Term::call(
            Term::atom("y"),
            Term::keywords(vec![("version", Term::int(1))]),
            Term::atom("nil"),
        );
        let call = Term::call(
            Term::atom("{}"),
            Term::list(vec![]),
            Term::list(vec![
                Term::atom("*"),
                Term::list(vec![]),
                Term::list(vec![x(), Term::int(2)]),
            ]),
        );
        let clause = |args: Vec<Term>, body: Term| {
            Term::tuple(vec![
                Term::list(vec![]),
                Term::list(args),
                Term::list(vec![]),
                body,
            ])
        };
        let definition = |name: &str, arity: i64, kind: &str, clause: Term| {
            Term::tuple(vec![
                Term::tuple(vec![Term::atom(name), Term::int(arity)]),
                Term::atom(kind),
                Term::list(vec![]),
                Term::list(vec![clause]),
            ])
        };
        let definitions = Term::list(vec![
            definition("double", 1, "defmacro", clause(vec![x()], call)),
            definition("double", 2, "def", clause(vec![x(), y], x())),
            definition(
                "spin",
                0,
                "defp",
                clause(
                    vec![],
                    Term::call(Term::atom("spin"), Term::list(vec![]), Term::list(vec![])),
                ),
            ),
        ]);
        Term::tuple(vec![
            Term::atom("elixir_v1"),
            Term::Map(vec![(Term::atom("definitions"), definitions)]),
            Term::list(vec![]),
        ])
    }

    #[test]
    fn a_tail_cycle_is_bounded_and_restores_the_enclosing_depth() {
        let mut program = Program::new();
        program.load("Elixir.M", &payload()).expect("loads");
        program.depth.set(MAX_DEPTH - 1);
        let Err(Stop::Unsupported(message)) = program.call("Elixir.M", "spin", vec![], true) else {
            panic!("the cycle should report the step limit");
        };
        assert!(
            message.contains("consecutive local tail calls"),
            "{message}"
        );
        assert_eq!(program.depth.get(), MAX_DEPTH - 1);
        assert!(
            matches!(program.call("Elixir.M", "spin", vec![], false), Err(Stop::Raised { reason, .. }) if is_atom(&reason,"undef"))
        );
    }

    #[test]
    fn a_macro_runs_on_the_code_of_its_arguments() {
        let mut program = Program::new();
        program.load("Elixir.M", &payload()).expect("loads");
        let code = Value::atom("a");
        let result = program
            .run_macro("Elixir.M", "double", vec![code], Value::nil(), None)
            .expect("runs");
        let expected = Value::tuple(vec![
            Value::atom("*"),
            Value::list(vec![]),
            Value::list(vec![Value::atom("a"), Value::Int(2)]),
        ]);
        assert!(exactly_equal(&result, &expected), "{result:?}");
    }

    #[test]
    fn a_function_or_a_missing_definition_is_no_macro() {
        let mut program = Program::new();
        program.load("Elixir.M", &payload()).expect("loads");
        for (module, arity) in [("Elixir.M", 2), ("Elixir.M", 3), ("Elixir.N", 1)] {
            let args = vec![Value::Int(1); arity];
            let Err(Stop::Unsupported(why)) =
                program.run_macro(module, "double", args, Value::nil(), None)
            else {
                panic!("{module}.double/{arity} ran as a macro");
            };
            assert!(why.contains("does not hold"), "{why}");
        }
    }
}
