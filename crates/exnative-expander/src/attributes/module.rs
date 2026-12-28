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
    pub file: String,
    pub attributes: Rc<RefCell<Attributes>>,
    pub(crate) defined: crate::functions::SharedDefinitions,
    pub(crate) body_eval: Rc<crate::state::BodyEval>,
    pub loaded: Rc<std::collections::BTreeMap<String, Option<crate::state::Exports>>>,
    pub queries: Option<Rc<crate::project::Queries>>,
    pub settings: Option<Rc<crate::settings::Settings>>,
    pub library: crate::library::Library,
}

impl Host for Module {
    fn call(&self, module: &str, function: &str, args: &[Value]) -> Option<Evaluated<Value>> {
        match (module, function, args) {
            ("Elixir.Regex", name, args) if !self.loaded.contains_key(module) => {
                return crate::regex::call(name, args);
            }
            ("Elixir.Macro", "escape", args) => {
                return Some(crate::macro_expand::escape_in_module(
                    args,
                    &self.loaded,
                    Some(&self.name),
                    Some(&self.defined),
                ));
            }
            ("Elixir.Macro", "to_string", [ast]) => {
                let Some(term) = ast.to_term() else {
                    return Some(unsupported("Macro.to_string/1 on a function"));
                };
                let text = crate::quoted::to_string(&term).unwrap_or_else(|| format!("{term:?}"));
                return Some(Ok(Value::Binary(text.into_bytes())));
            }
            ("Elixir.IO", "puts" | "write", [Value::Binary(bytes)]) => {
                let mut diagnostics = self.diagnostics.borrow_mut();
                diagnostics.stdout.extend_from_slice(bytes);
                if function == "puts" {
                    diagnostics.stdout.push(b'\n');
                }
                return Some(Ok(Value::atom("ok")));
            }
            ("Elixir.File", "read!", [path]) => return Some(self.read(path)),
            ("Elixir.File", "read", [Value::Binary(bytes)]) => {
                let path = std::str::from_utf8(bytes).ok()?;
                let path = self.settings.as_ref().map(|s| s.resource(&self.file, path));
                let args = [Value::Binary(
                    path.as_deref()
                        .map_or(bytes.as_slice(), str::as_bytes)
                        .to_vec(),
                )];
                return self.host.as_ref()?.0.call(module, function, &args);
            }
            ("Elixir.File", "stream!", [path]) => return Some(self.stream_lines(path)),
            (
                "Elixir.ExNative.Module",
                "__store_definition__",
                [Value::Atom(target), Value::Int(env_id), form],
            ) if *target == self.name => {
                let Some(term) = form.to_term() else {
                    return Some(unsupported("a generated definition holding a function"));
                };
                let Ok(id) = usize::try_from(*env_id) else {
                    return Some(unsupported("an invalid generated definition id"));
                };
                let Some((name, arity)) = crate::kernel_macros::defined_function(&term) else {
                    return Some(unsupported("a generated definition with an invalid head"));
                };
                let result = Value::tuple(vec![Value::atom(name), Value::Int(arity as i64)]);
                let file = self.attributes.borrow_mut().take_file();
                self.body_eval
                    .generated_defs
                    .borrow_mut()
                    .forms
                    .push((id, term, file));
                return Some(Ok(result));
            }
            ("Elixir.Application", _, _) => return self.settings.as_ref()?.lookup(function, args),
            ("Elixir.Record", _, _) => {
                if let Some(result) = super::record::call(function, args, self.loader.as_ref()) {
                    return Some(result);
                }
            }
            ("Elixir.EEx", _, _) => {
                if let Some(result) = super::eex::call(function, args, self.loader.as_ref()) {
                    return Some(result);
                }
            }
            ("Elixir.Mix", "env", []) => {
                if let Some(env) = self.settings.as_ref().and_then(|s| s.environment()) {
                    return Some(Ok(Value::atom(env)));
                }
            }
            ("Elixir.Mix.Project", "config", []) => {
                if let Some((app, version)) = self
                    .settings
                    .as_ref()
                    .and_then(|s| s.package_for(&self.file))
                {
                    return Some(Ok(Value::list(vec![
                        Value::tuple(vec![Value::atom("app"), Value::atom(app)]),
                        Value::tuple(vec![
                            Value::atom("version"),
                            Value::Binary(version.as_bytes().to_vec()),
                        ]),
                    ])));
                }
            }
            ("Elixir.Code", "can_await_module_compilation?", []) => {
                return Some(Ok(Value::boolean(false)));
            }
            // Like frontend/project.exs with --no-listeners, independent
            // expansion starts no Mix listeners or project services.
            // Defining a module does not register a process. Restrict this to
            // names owned by the project or its dependencies. OTP and
            // host services cannot be inferred from the source set.
            ("erlang", "whereis", [Value::Atom(name)])
                if self.settings.is_some()
                    && name.starts_with("Elixir.")
                    && crate::kernel::exports(name).is_none()
                    && (name == &self.name
                        || self.loaded.contains_key(name)
                        || self.queries.as_ref().is_some_and(|q| q.declared(name))) =>
            {
                return Some(Ok(Value::atom("undefined")));
            }
            ("Elixir.Code", "ensure_compiled" | "ensure_loaded", [Value::Atom(name)]) => {
                return Some(self.ensure_compiled(name));
            }
            ("Elixir.Code", "ensure_compiled!", [Value::Atom(name)]) => {
                return Some(match self.ensure_compiled(name) {
                    Ok(Value::Tuple(parts)) if matches!(parts.first(), Some(Value::Atom(a)) if a == "module") => {
                        Ok(Value::atom(name))
                    }
                    Ok(_) => unsupported(format!("Code.ensure_compiled!({name}) failed")),
                    Err(e) => Err(e),
                });
            }
            (
                "Elixir.Code",
                "ensure_loaded?" | "ensure_compiled?" | "loaded?",
                [Value::Atom(name)],
            ) => {
                return Some(self.ensure_loaded_bool(name));
            }
            ("Elixir.Code", "string_to_quoted" | "string_to_quoted!", [Value::Binary(src)]) => {
                return Some(crate::macro_expand::code_string_to_quoted(
                    src,
                    None,
                    function.ends_with('!'),
                ));
            }
            (
                "Elixir.Code",
                "string_to_quoted" | "string_to_quoted!",
                [Value::Binary(src), opts],
            ) => {
                return Some(crate::macro_expand::code_string_to_quoted(
                    src,
                    Some(opts),
                    function.ends_with('!'),
                ));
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
            (target, "__struct__", [])
                if !self.loaded.contains_key(target)
                    && let Some(val) = crate::structs::eval_default_struct(target) =>
            {
                return Some(Ok(val));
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
        if matches!(function, "concat" | "safe_concat" | "split") {
            return None;
        }
        let [Value::Atom(target), rest @ ..] = args else {
            return None;
        };
        if function == "create"
            && let [quoted, location] = rest
        {
            return Some(self.create_module(target, quoted, location));
        }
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
        {
            let resource = self.settings.as_ref().map(|s| s.resource(&self.file, path));
            if let Some(text) = (loader.0)(resource.as_deref().unwrap_or(path)) {
                return Ok(Value::Binary(text.into_bytes()));
            }
        }
        unsupported("File.read! needs a text resource provided by the source loader")
    }

    fn stream_lines(&self, path: &Value) -> Evaluated<Value> {
        let Value::Binary(bytes) = self.read(path)? else {
            return unsupported("File.stream! received a non-binary resource");
        };
        let mut lines = Vec::new();
        for slice in bytes.split_inclusive(|&b| b == b'\n') {
            lines.push(Value::Binary(slice.to_vec()));
        }
        Ok(Value::list(lines))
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
        let generated = matches!((func, arity), ("__info__", 1) | ("module_info", 0 | 1));
        if let Some(Some(exports)) = self.loaded.get(target) {
            return Ok(Value::boolean(
                generated || exports.iter().any(|(n, a)| n == func && *a == arity),
            ));
        }
        if let Some((funcs, _)) = crate::kernel::exports(target) {
            return Ok(Value::boolean(
                generated || funcs.iter().any(|(n, a)| *n == func && *a == arity),
            ));
        }
        if generated && is_otp_erlang_module(target) {
            return Ok(Value::boolean(func == "module_info"));
        }
        if target != self.name && self.queries.as_ref().is_some_and(|q| q.missing(target)) {
            return Ok(Value::boolean(false));
        }
        unsupported(format!(
            "function_exported? awaiting {target}.{func}/{arity}"
        ))
    }

    fn create_module(&self, target: &str, quoted: &Value, location: &Value) -> Evaluated<Value> {
        let Some(term) = quoted.to_term() else {
            return unsupported("Module.create/3 with a body holding a function");
        };
        let body = match term {
            Term::List { items, tail: None } => Term::call(
                Term::atom("__block__"),
                Term::list(vec![]),
                Term::list(items),
            ),
            other => other,
        };
        let line = match location {
            Value::List { items, tail: None } => items
                .iter()
                .find_map(|item| match item {
                    Value::Tuple(pair)
                        if matches!(
                            pair.as_slice(),
                            [Value::Atom(k), Value::Int(_)] if k == "line"
                        ) =>
                    {
                        let Value::Int(n) = pair[1] else { return None };
                        Some(n)
                    }
                    _ => None,
                })
                .unwrap_or(1),
            Value::Map(entries) => entries
                .iter()
                .find_map(|(k, v)| match (k, v) {
                    (Value::Atom(key), Value::Int(n)) if key == "line" => Some(*n),
                    _ => None,
                })
                .unwrap_or(1),
            _ => 1,
        };
        self.body_eval
            .created_modules
            .borrow_mut()
            .push((target.to_owned(), body, line));
        Ok(Value::tuple(vec![
            Value::atom("module"),
            Value::atom(target),
            Value::Binary(Vec::new()),
            Value::atom("ok"),
        ]))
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
            ("put_attribute", [value]) if name == "on_load" => {
                self.put_macro_attribute(name, value, 0)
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
            Some(value) => super::attr_value::term_to_value(&value).ok_or_else(|| {
                Stop::Unsupported("an attribute whose value the evaluator cannot hold".into())
            }),
            None => Ok(default.cloned().unwrap_or_else(Value::nil)),
        }
    }

    fn put_macro_attribute(&mut self, name: &str, value: &Value, line: i64) -> Evaluated<Value> {
        let Some(term) = super::attr_value::value_to_term(value) else {
            return unsupported("an attribute holding a function");
        };
        match self.apply_set(name, term, line) {
            Ok(()) => Ok(Value::atom("ok")),
            Err(crate::Stop::Unsupported(why)) => unsupported(why),
            Err(crate::Stop::Raised(exception)) if name == "on_load" => unsupported(
                exception
                    .detail
                    .and_then(|detail| detail.message)
                    .unwrap_or(exception.module),
            ),
            Err(other) => unsupported(format!("setting @{name}: {other:?}")),
        }
    }

    fn put_value(&mut self, name: &str, value: &Value) -> Evaluated<Value> {
        let Some(term) = super::attr_value::value_to_term(value) else {
            return unsupported("an attribute holding a function");
        };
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
        // Built-in persisted attributes precede registered ones. Keep
        // external resources in declaration order, including repeats.
        for name in ["behaviour", "external_resource", "on_load"]
            .into_iter()
            .chain(
                self.persisted
                    .iter()
                    .map(String::as_str)
                    .filter(|&key| key != "on_load"),
            )
        {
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
