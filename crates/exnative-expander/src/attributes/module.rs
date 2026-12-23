//! The open module visible to code running in its own body. Definitions
//! become visible when their declaration executes. Registered attributes
//! preserve declaration order in debug info and read newest values first.

use std::cell::RefCell;
use std::rc::Rc;

use exnative_eval::{Evaluated, Host, Stop, Value, unsupported};
use exnative_syntax::term::Term;

use super::Attributes;
use crate::meta;

#[derive(Debug)]
pub(super) struct Module {
    pub diagnostics: Rc<RefCell<crate::warnings::Warnings>>,
    pub loader: Option<crate::state::Loader>,
    pub host: Option<crate::state::ExtraHost>,
    pub name: String,
    pub attributes: Rc<RefCell<Attributes>>,
    pub(crate) defined: crate::functions::SharedDefinitions,
    pub loaded: Rc<std::collections::BTreeMap<String, Option<crate::state::Exports>>>,
    pub queries: Option<Rc<crate::project::Queries>>,
    pub settings: Option<Rc<crate::settings::Settings>>,
    pub library: crate::library::Library,
}

impl Host for Module {
    fn call(&self, module: &str, function: &str, args: &[Value]) -> Option<Evaluated<Value>> {
        match (module, function, args) {
            ("Elixir.Macro", "escape", [value]) => return Some(crate::macro_expand::escape(value)),
            ("Elixir.IO", "puts" | "write", [Value::Binary(bytes)]) => {
                let mut diagnostics = self.diagnostics.borrow_mut();
                diagnostics.stdout.extend_from_slice(bytes);
                if function == "puts" {
                    diagnostics.stdout.push(b'\n');
                }
                return Some(Ok(Value::atom("ok")));
            }
            ("Elixir.File", "read!", [path]) => return Some(self.read(path)),
            ("Elixir.Application", _, _) => return self.settings.as_ref()?.lookup(function, args),
            ("Elixir.Mix", "env", []) => {
                if let Some(env) = self.settings.as_ref().and_then(|s| s.environment()) {
                    return Some(Ok(Value::atom(env)));
                }
            }
            ("Elixir.Code", "ensure_compiled" | "ensure_loaded", [Value::Atom(name)]) => {
                return Some(self.ensure_compiled(name));
            }
            ("Elixir.Code", "ensure_loaded?" | "ensure_compiled?", [Value::Atom(name)]) => {
                return Some(self.ensure_loaded_bool(name));
            }
            (
                "Elixir.Kernel",
                "function_exported?",
                [Value::Atom(target), Value::Atom(func), Value::Int(arity)],
            )
            | (
                "erlang",
                "function_exported",
                [Value::Atom(target), Value::Atom(func), Value::Int(arity)],
            ) => {
                return Some(self.function_exported(target, func, *arity));
            }
            ("Elixir.Kernel.ParallelCompiler", "pmap", [items, fun]) => {
                return Some(exnative_eval::compiler_map(
                    &self.library.program(),
                    &self.name,
                    items,
                    fun,
                ));
            }
            _ => {}
        }
        if module != "Elixir.Module" {
            return self
                .host
                .as_ref()
                .and_then(|host| host.0.call(module, function, args));
        }
        let [Value::Atom(target), rest @ ..] = args else {
            return None;
        };
        if *target != self.name {
            return Some(unsupported("Module call on another module"));
        }
        match (function, rest) {
            ("open?", []) => Some(Ok(Value::boolean(true))),
            ("defines?", [Value::Tuple(key)]) => Some(self.defines(key, None)),
            ("defines?", [Value::Tuple(key), Value::Atom(kind)]) => {
                Some(self.defines(key, Some(kind)))
            }
            (_, [Value::Atom(name), args @ ..]) => {
                self.attributes.borrow_mut().call(function, name, args)
            }
            _ => None,
        }
    }
}

impl Module {
    /// Resolve only through the loader provided for this expansion. In
    /// particular, the host never opens a path in the compiler process.
    /// A single accumulated @external_resource is one-element chardata.
    fn read(&self, path: &Value) -> Evaluated<Value> {
        let path = match path {
            Value::List { items, tail: None } if items.len() == 1 => &items[0],
            other => other,
        };
        if let Value::Binary(bytes) = path
            && let Ok(path) = std::str::from_utf8(bytes)
            && let Some(loader) = &self.loader
            && let Some(text) = (loader.0)(path)
        {
            return Ok(Value::Binary(text.into_bytes()));
        }
        unsupported("File.read! needs a text resource provided by the source loader")
    }

    fn ensure_compiled(&self, name: &str) -> Evaluated<Value> {
        if matches!(self.loaded.get(name), Some(Some(_)))
            || crate::kernel::exports(name).is_some()
            || is_otp_erlang_module(name)
        {
            return Ok(Value::tuple(vec![Value::atom("module"), Value::atom(name)]));
        }
        if name == "zstd"
            || (name != self.name && self.queries.as_ref().is_some_and(|q| q.missing(name)))
        {
            return Ok(Value::tuple(vec![
                Value::atom("error"),
                Value::atom("nofile"),
            ]));
        }
        unsupported(format!("Code.ensure_compiled awaiting {name}"))
    }

    fn ensure_loaded_bool(&self, name: &str) -> Evaluated<Value> {
        match self.ensure_compiled(name)? {
            Value::Tuple(parts) if matches!(parts.first(), Some(Value::Atom(tag)) if tag == "module") => {
                Ok(Value::boolean(true))
            }
            _ => Ok(Value::boolean(false)),
        }
    }

    fn function_exported(&self, target: &str, func: &str, arity: i64) -> Evaluated<Value> {
        let Ok(arity) = usize::try_from(arity) else {
            return Ok(Value::boolean(false));
        };
        if let Some(Some(exports)) = self.loaded.get(target) {
            return Ok(Value::boolean(
                exports.iter().any(|(n, a)| n == func && *a == arity),
            ));
        }
        if let Some((funcs, _)) = crate::kernel::exports(target) {
            return Ok(Value::boolean(
                funcs.iter().any(|(n, a)| *n == func && *a == arity),
            ));
        }
        if target != self.name && self.queries.as_ref().is_some_and(|q| q.missing(target)) {
            return Ok(Value::boolean(false));
        }
        unsupported(format!(
            "function_exported? awaiting {target}.{func}/{arity}"
        ))
    }

    fn defines(&self, key: &[Value], kind: Option<&str>) -> Evaluated<Value> {
        let [Value::Atom(name), Value::Int(arity @ 0..=255)] = key else {
            return unsupported("Module.defines? with an invalid signature");
        };
        let table = self.defined.borrow();
        Ok(Value::boolean(
            table
                .get(&(name.to_string(), *arity as usize))
                .is_some_and(|def| !def.clauses.is_empty() && kind.is_none_or(|k| def.kind == k)),
        ))
    }
}

fn is_otp_erlang_module(name: &str) -> bool {
    matches!(
        name,
        "application"
            | "array"
            | "atomics"
            | "binary"
            | "calendar"
            | "code"
            | "counters"
            | "crypto"
            | "dets"
            | "digraph"
            | "erlang"
            | "ets"
            | "file"
            | "filename"
            | "gb_sets"
            | "gb_trees"
            | "gen_server"
            | "gen_statem"
            | "gen_tcp"
            | "gen_udp"
            | "inet"
            | "io"
            | "io_lib"
            | "lists"
            | "logger"
            | "maps"
            | "math"
            | "net"
            | "orddict"
            | "ordsets"
            | "os"
            | "persistent_term"
            | "pg"
            | "proplists"
            | "public_key"
            | "queue"
            | "rand"
            | "re"
            | "socket"
            | "ssl"
            | "string"
            | "supervisor"
            | "timer"
            | "unicode"
            | "uri_string"
            | "zlib"
    )
}

impl Attributes {
    fn call(&mut self, function: &str, name: &str, args: &[Value]) -> Option<Evaluated<Value>> {
        Some(match (function, args) {
            ("__get_attribute__", [_, _]) | ("get_attribute", []) => self.get(name, false, None),
            ("get_attribute", [default]) => self.get(name, false, Some(default)),
            ("get_last_attribute", []) => self.get(name, true, None),
            ("get_last_attribute", [default]) => self.get(name, true, Some(default)),
            ("has_attribute?", []) => Ok(Value::boolean(self.has(name))),
            ("__put_attribute__", [value, Value::Int(line), _]) => {
                self.put_macro_attribute(name, value, *line)
            }
            ("put_attribute", [value]) => self.put_value(name, value),
            ("delete_attribute", []) => self.delete(name),
            ("register_attribute", [options]) => self.register(name, options),
            _ => return None,
        })
    }

    fn has(&self, name: &str) -> bool {
        self.set.contains_key(name)
            || self.registered.contains(name)
            || self.accumulated.contains_key(name)
            || super::ACCUMULATED.contains(&name)
    }

    fn get(&mut self, name: &str, last: bool, default: Option<&Value>) -> Evaluated<Value> {
        let term = if last
            && (super::ACCUMULATED.contains(&name) || self.accumulated.contains_key(name))
        {
            self.accumulated.get(name).and_then(|v| v.last()).cloned()
        } else {
            self.read(name)
        };
        match term {
            Some(value) => Value::from_term(&value).ok_or_else(|| {
                Stop::Unsupported("an attribute whose value the evaluator cannot hold".into())
            }),
            None => Ok(default.cloned().unwrap_or_else(Value::nil)),
        }
    }

    fn put_macro_attribute(&mut self, name: &str, value: &Value, line: i64) -> Evaluated<Value> {
        let Some(term) = value.to_term() else {
            return unsupported("an attribute holding a function");
        };
        match self.apply_set(name, term, line) {
            Ok(()) => Ok(Value::atom("ok")),
            Err(crate::Stop::Unsupported(why)) => unsupported(why),
            Err(other) => unsupported(format!("setting @{name}: {other:?}")),
        }
    }

    fn put_value(&mut self, name: &str, value: &Value) -> Evaluated<Value> {
        let Some(term) = value.to_term() else {
            return unsupported("an attribute holding a function");
        };
        if super::DOCS.contains(&name) {
            return unsupported("a documentation attribute set through Module");
        }
        if super::ACCUMULATED.contains(&name) || self.accumulated.contains_key(name) {
            self.accumulated
                .entry(name.to_owned())
                .or_default()
                .push(term);
        } else {
            // Module.put_attribute has no source location for an unused write.
            self.implicit(name, term);
        }
        Ok(Value::atom("ok"))
    }

    fn delete(&mut self, name: &str) -> Evaluated<Value> {
        let value = self.get(name, false, None)?;
        if let Some(items) = self.accumulated.get_mut(name) {
            items.clear();
        } else {
            self.set.remove(name);
            self.registered.remove(name);
            self.warned.retain(|key| key != name);
        }
        Ok(value)
    }

    fn register(&mut self, name: &str, options: &Value) -> Evaluated<Value> {
        let Some(opts) = options.to_term() else {
            return unsupported("dynamic attribute options");
        };
        if self.has(name) || meta::list(&opts).is_none_or(|items| items.iter().any(|item| {
            !matches!(item, Term::Tuple(pair) if matches!(pair.as_slice(), [Term::Atom(key), Term::Atom(value)]
                if matches!(key.as_str(), "accumulate" | "persist") && matches!(value.as_str(), "true" | "false")))
        })) {
            return unsupported("a repeated attribute registration or unknown options");
        }
        self.registered.insert(name.to_owned());
        if meta::is_true(&opts, "accumulate") {
            self.accumulated.insert(name.to_owned(), Vec::new());
        }
        if meta::is_true(&opts, "persist") {
            self.persisted.push(name.to_owned());
        }
        Ok(Value::atom("ok"))
    }

    pub(crate) fn persisted(&self) -> Vec<Term> {
        let mut pairs = Vec::new();
        if let Some(values) = self.accumulated.get("behaviour") {
            pairs.extend(
                values
                    .iter()
                    .map(|value| Term::tuple(vec![Term::atom("behaviour"), value.clone()])),
            );
        }
        for name in &self.persisted {
            if let Some(values) = self.accumulated.get(name) {
                pairs.extend(
                    values
                        .iter()
                        .map(|value| Term::tuple(vec![Term::atom(name), value.clone()])),
                );
            } else if let Some((value, _)) = self.set.get(name) {
                pairs.push(Term::tuple(vec![Term::atom(name), value.clone()]));
            }
        }
        pairs
    }
}
