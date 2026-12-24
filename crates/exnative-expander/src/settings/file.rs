//! Interpret a build configuration in source order. Each file and each
//! selected branch owns its lexical state. Only settings cross scopes.
mod clauses;
use super::{
    Env, ExState, Expanded, Library, Settings, Stop, Term, Value, expand, merge, unsupported,
};
use crate::meta::{atom, get, list, triple};
use exnative_eval::{Evaluated, Host, Program, evaluate_in, value::Bindings};
use std::collections::BTreeSet;
use std::rc::Rc;

#[derive(Debug)]
struct ConfigHost {
    build_path: String,
}

fn expand_posix_path(path: &str, base: &str) -> String {
    let combined = if path.starts_with('/') {
        path.to_owned()
    } else if base.ends_with('/') {
        format!("{base}{path}")
    } else {
        format!("{base}/{path}")
    };
    let absolute = combined.starts_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for seg in combined.split('/') {
        match seg {
            "" | "." => continue,
            ".." => {
                if !parts.is_empty() && parts.last() != Some(&"..") {
                    parts.pop();
                } else if !absolute {
                    parts.push("..");
                }
            }
            other => parts.push(other),
        }
    }
    if absolute {
        format!("/{}", parts.join("/"))
    } else if parts.is_empty() {
        ".".to_owned()
    } else {
        parts.join("/")
    }
}

fn join_posix_paths(left: &str, right: &str) -> String {
    if right.starts_with('/') || left.is_empty() {
        right.to_owned()
    } else if right.is_empty() {
        left.to_owned()
    } else {
        format!(
            "{}/{}",
            left.trim_end_matches('/'),
            right.trim_start_matches('/')
        )
    }
}

impl Host for ConfigHost {
    fn call(&self, module: &str, function: &str, args: &[Value]) -> Option<Evaluated<Value>> {
        let value = match (module, function, args) {
            ("Elixir.Mix.Project", "build_path", []) => {
                Value::Binary(self.build_path.as_bytes().to_vec())
            }
            ("Elixir.Path", "expand", [Value::Binary(path), Value::Binary(base)]) => {
                let path = std::str::from_utf8(path).ok()?;
                let base = std::str::from_utf8(base).ok()?;
                Value::Binary(expand_posix_path(path, base).into_bytes())
            }
            ("Elixir.Path", "join", [Value::Binary(left), Value::Binary(right)]) => {
                let left = std::str::from_utf8(left).ok()?;
                let right = std::str::from_utf8(right).ok()?;
                Value::Binary(join_posix_paths(left, right).into_bytes())
            }
            ("Elixir.Path", "join", [Value::List { items, tail: None }]) => {
                let mut acc = String::new();
                for item in items {
                    let Value::Binary(bytes) = item else {
                        return None;
                    };
                    let seg = std::str::from_utf8(bytes).ok()?;
                    acc = join_posix_paths(&acc, seg);
                }
                Value::Binary(acc.into_bytes())
            }
            _ => return None,
        };
        Some(Ok(value))
    }
}

/// Keep source provenance in lockstep with evaluation. The application
/// and key are evaluated atoms, while the value retains its syntax.
pub enum ConfigStep<'a> {
    Bind(&'a Term, &'a Term),
    Pattern(&'a Term, &'a Term),
    Expression(&'a Term),
    Enter,
    Leave,
    Write {
        app: &'a str,
        key: Option<&'a str>,
        value: &'a Term,
    },
}

struct Scope {
    forms: std::vec::IntoIter<Term>,
    env: Env,
    state: ExState,
    bindings: Bindings,
}

fn forms(mut tree: Term) -> std::vec::IntoIter<Term> {
    if let Term::Tuple(parts) = &mut tree
        && let [Term::Atom(name), _, Term::List { items, tail: None }] = parts.as_mut_slice()
        && name == "__block__"
    {
        return std::mem::take(items).into_iter();
    }
    vec![tree].into_iter()
}

impl Scope {
    fn eval(mut self, program: &Program, form: &Term, reason: &str) -> Expanded<(Self, Value)> {
        let (expr, next, env) = expand(form, self.state, self.env)?;
        self.state = next;
        self.env = env;
        let value = evaluate_in(program, "Elixir.Config", &expr, &mut self.bindings)
            .map_err(|err| Stop::Unsupported(format!("{reason} ({err:?})")))?;
        Ok((self, value))
    }
}

pub struct ConfigFile {
    current: Scope,
    parents: Vec<Scope>,
    profile: (String, String),
    build_path: Option<String>,
}

impl ConfigFile {
    pub fn new(tree: Term, path: &str, environment: &str, target: &str, library: &Library) -> Self {
        let mut env = Env::new(path);
        env.library = library.clone();
        Self {
            current: Scope {
                forms: forms(tree),
                env,
                state: ExState::new(),
                bindings: Default::default(),
            },
            parents: Vec::new(),
            profile: (environment.to_owned(), target.to_owned()),
            build_path: None,
        }
    }

    pub fn with_build_path(mut self, build_path: String) -> Self {
        self.build_path = Some(build_path);
        self
    }

    /// Yield at each import, retaining the continuation even inside a
    /// branch. The loader controls filesystem access and cycle checks.
    pub fn evaluate(
        mut self,
        settings: &mut Settings,
        mut observe: impl FnMut(ConfigStep<'_>),
    ) -> Expanded<Option<(String, Self)>> {
        let mut program = self.current.env.library.program();
        if let Some(build_path) = &self.build_path {
            program = program.with_host(Rc::new(ConfigHost {
                build_path: build_path.clone(),
            }));
        }
        loop {
            let Some(form) = self.current.forms.next() else {
                let Some(parent) = self.parents.pop() else {
                    return Ok(None);
                };
                self.current = parent;
                observe(ConfigStep::Leave);
                continue;
            };
            if matches!(atom(&form), Some("nil" | "ok")) {
                continue;
            }
            let Some((Term::Atom(name), _, args)) = triple(&form) else {
                return unsupported("a configuration statement");
            };
            let args = list(args).unwrap_or_default();
            if matches!(name.as_str(), "case" | "cond") {
                let (subject, options) = match (name.as_str(), args) {
                    ("case", [source, options]) => {
                        let (scope, value) = self.current.eval(
                            &program,
                            source,
                            "an unevaluable configuration case subject",
                        )?;
                        self.current = scope;
                        observe(ConfigStep::Expression(source));
                        (Some((source, value)), options)
                    }
                    ("cond", [options]) => (None, options),
                    _ => return unsupported("invalid configuration branch"),
                };
                let child = self.current.select(
                    &program,
                    subject.as_ref().map(|(source, value)| (*source, value)),
                    options,
                    &mut observe,
                )?;
                self.parents
                    .push(std::mem::replace(&mut self.current, child));
                continue;
            }
            if name == "alias" {
                (_, self.current.state, self.current.env) =
                    expand(&form, self.current.state, self.current.env)?;
                continue;
            }
            if name == "import"
                && let [module, options @ ..] = args
                && (options.is_empty()
                    || matches!(options, [opts] if list(opts).is_some_and(|items| items.len() == 1)
                    && matches!(get(opts, "warn").and_then(atom), Some("true" | "false"))))
            {
                let (module, _, _) =
                    expand(module, self.current.state.clone(), self.current.env.clone())?;
                if atom(&module) == Some("Elixir.Config") {
                    self.current.env.config_env = Some(Box::new(self.profile.clone()));
                    continue;
                }
            }
            if name == "="
                && let [pattern, value] = args
            {
                (self.current, _) =
                    self.current
                        .eval(&program, &form, "an unevaluable configuration binding")?;
                observe(ConfigStep::Bind(pattern, value));
                continue;
            }
            if matches!(name.as_str(), "if" | "unless")
                && let [condition, options] = args
            {
                let Some(yes) = get(options, "do") else {
                    return unsupported("a conditional without do");
                };
                let no = get(options, "else");
                if !list(options).is_some_and(|items| items.len() == 1 + usize::from(no.is_some()))
                {
                    return unsupported("unexpected configuration conditional options");
                }
                let (parent, choice) = self.current.eval(
                    &program,
                    condition,
                    "an unevaluable configuration condition",
                )?;
                observe(ConfigStep::Expression(condition));
                let branch = if choice.is_truthy() == (name == "if") {
                    Some(yes)
                } else {
                    no
                };
                self.current = parent;
                if let Some(body) = branch {
                    let child = self.current.branch(body);
                    self.parents
                        .push(std::mem::replace(&mut self.current, child));
                    observe(ConfigStep::Enter);
                }
                continue;
            }
            if self.current.env.config_env.is_none() {
                return unsupported(format!("a configuration call to {name}"));
            }
            if name == "import_config"
                && let [file] = args
            {
                let reason = "import_config without an evaluable binary path";
                let (scope, result) = self.current.eval(&program, file, reason)?;
                self.current = scope;
                observe(ConfigStep::Expression(file));
                let Value::Binary(bytes) = result else {
                    return unsupported(reason);
                };
                let Ok(file) = std::str::from_utf8(&bytes) else {
                    return unsupported("non-UTF-8 configuration path");
                };
                return Ok(Some((file.to_owned(), self)));
            }
            if name != "config" {
                return unsupported(format!("a configuration call to {name}"));
            }
            let (app, key, value, options) = match args {
                [app, values] => (app, None, values, values.clone()),
                [app, key, value] => (
                    app,
                    Some(key),
                    value,
                    Term::list(vec![Term::tuple(vec![key.clone(), value.clone()])]),
                ),
                _ => return unsupported("invalid config arity"),
            };
            let pair = Term::tuple(vec![app.clone(), options]);
            let reason = "configuration without evaluable keyword options";
            let (scope, evaluated) = self.current.eval(&program, &pair, reason)?;
            self.current = scope;
            let Value::Tuple(parts) = evaluated else {
                return unsupported(reason);
            };
            let [Value::Atom(application), Value::List { items, tail: None }] = parts.as_slice()
            else {
                return unsupported(
                    "configuration requires an atom application and keyword options",
                );
            };
            observe(ConfigStep::Expression(app));
            if let Some(key) = key {
                observe(ConfigStep::Expression(key));
            } else {
                observe(ConfigStep::Write {
                    app: application,
                    key: None,
                    value,
                });
            }
            let mut keys = BTreeSet::new();
            for item in items {
                let Value::Tuple(pair) = item else {
                    return unsupported("a non-pair in configuration");
                };
                let [Value::Atom(field), setting] = pair.as_slice() else {
                    return unsupported("a configuration key other than an atom");
                };
                if !keys.insert(field) {
                    return unsupported("a repeated application key in one configuration call");
                }
                if key.is_some() {
                    observe(ConfigStep::Write {
                        app: application,
                        key: Some(field),
                        value,
                    });
                }
                settings
                    .configured
                    .entry((application.clone(), field.clone()))
                    .and_modify(|old| *old = merge::merge(old, setting))
                    .or_insert_with(|| setting.clone());
            }
        }
    }
}
