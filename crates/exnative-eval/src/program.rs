//! The modules the evaluator can call: their definitions as expansion
//! leaves them, read from the `{:elixir_v1, info, specs}` payload Elixir
//! writes in a module's debug info and ExNative's expander produces.

use std::cell::Cell;
use std::collections::BTreeMap;

use exnative_syntax::term::{Integer, Term};

use crate::eval::Frame;
use crate::value::{Bindings, Value};
use crate::{Evaluated, error, unsupported};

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

/// The modules loaded, by name, each with its definitions by name and
/// arity.
#[derive(Debug, Default)]
pub struct Program {
    modules: BTreeMap<String, BTreeMap<(String, usize), Vec<Clause>>>,
    depth: Cell<usize>,
}

impl Program {
    pub fn new() -> Self {
        Self::default()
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
            let (name, arity, clauses) = definition_parts(definition)?;
            definitions.insert((name, arity), clauses);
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
    /// define raises `undef`.
    pub fn call(&self, module: &str, function: &str, args: Vec<Value>) -> Evaluated<Value> {
        let Some(definitions) = self.modules.get(module) else {
            return unsupported(format!(
                "a call to {module}.{function}/{}, a module not loaded",
                args.len()
            ));
        };
        let Some(clauses) = definitions.get(&(function.to_owned(), args.len())) else {
            return error(Value::atom("undef"));
        };
        let depth = self.depth.get();
        if depth >= MAX_DEPTH {
            return unsupported(format!("calls nested more than {MAX_DEPTH} deep"));
        }
        self.depth.set(depth + 1);
        let result = self.run_clauses(module, clauses, &args);
        self.depth.set(depth);
        result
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

/// `{{name, arity}, kind, meta, clauses}`, each clause `{meta, args,
/// guards, body}`.
fn definition_parts(definition: &Term) -> Evaluated<(String, usize, Vec<Clause>)> {
    let shape = || unsupported("a definition of another shape");
    let Term::Tuple(parts) = definition else {
        return shape();
    };
    let [
        Term::Tuple(key),
        Term::Atom(_kind),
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
    Ok((name.clone(), arity, clauses))
}
