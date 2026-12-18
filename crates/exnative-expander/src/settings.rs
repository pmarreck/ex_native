//! Compile-time application settings for one Mix project. Evaluate
//! configuration with the independent interpreter. Never read the
//! machine's own Mix environment or another project's application state.

mod access;
mod merge;
use std::collections::{BTreeMap, BTreeSet};

use exnative_eval::{Evaluated, Value, evaluate_in};
use exnative_syntax::parse::{Options, string_to_quoted};
use exnative_syntax::term::Term;

use crate::expand::{Out, expand};
use crate::library::Library;
use crate::meta::{atom, list, triple};
use crate::state::{Env, ExState};
use crate::{Expanded, Stop, unsupported};

#[derive(Debug, Default)]
pub struct Settings(BTreeMap<(String, String), Value>);

impl Settings {
    /// The two config forms from Config's public interface. Require
    /// explicit import before interpreting local calls as Config macros.
    pub fn read(source: &str, environment: &str, library: &Library) -> Expanded<Self> {
        let path = "config/config.exs";
        let options = Options {
            columns: true,
            token_metadata: false,
        };
        let tree = string_to_quoted(source, path, options)
            .map_err(|err| Stop::Unsupported(format!("configuration syntax: {err:?}")))?;
        Self::from_forms(tree, path, environment, "host", library)
    }

    /// Interpret the same parsed forms that the project source checks
    /// and alias table consumed, preserving the original file path.
    pub fn from_forms(
        tree: Term,
        path: &str,
        environment: &str,
        target: &str,
        library: &Library,
    ) -> Expanded<Self> {
        let mut settings = Self::default();
        let input = ConfigFile::new(tree, path, environment, target, library);
        if input.evaluate(&mut settings)?.is_some() {
            return unsupported("import_config without a project loader");
        }
        Ok(settings)
    }
}

/// Lexical state for one configuration file. Imports share the settings,
/// but start with fresh bindings and a fresh Config import scope.
pub struct ConfigFile {
    forms: std::vec::IntoIter<Term>,
    env: Env,
    state: ExState,
    bindings: exnative_eval::value::Bindings,
    profile: (String, String),
}

impl ConfigFile {
    pub fn new(
        mut tree: Term,
        path: &str,
        environment: &str,
        target: &str,
        library: &Library,
    ) -> Self {
        let forms = if let Term::Tuple(parts) = &mut tree
            && let [Term::Atom(name), _, Term::List { items, tail: None }] = parts.as_mut_slice()
            && name == "__block__"
        {
            std::mem::take(items)
        } else {
            vec![tree]
        };
        let mut env = Env::new(path);
        env.library = library.clone();
        Self {
            forms: forms.into_iter(),
            env,
            state: ExState::new(),
            bindings: Default::default(),
            profile: (environment.to_owned(), target.to_owned()),
        }
    }

    /// Yield control to the project loader at an import. Keeping the
    /// continuation as data lets deeply nested imports use a single
    /// evaluator stack and report errors in their own source file.
    pub fn evaluate(mut self, settings: &mut Settings) -> Expanded<Option<(String, Self)>> {
        let program = self.env.library.program();
        for form in self.forms.by_ref() {
            let Some((Term::Atom(name), _, args)) = triple(&form) else {
                return unsupported("a configuration statement");
            };
            let args = list(args).unwrap_or_default();
            if name == "import"
                && let [module] = args
            {
                let (module, _, _) = expand(module, self.state.clone(), self.env.clone())?;
                if atom(&module) == Some("Elixir.Config") {
                    self.env.config_env = Some(self.profile.clone());
                    continue;
                }
            }
            if name == "=" {
                let (expression, next, next_env) = expand(&form, self.state, self.env)?;
                self.state = next;
                self.env = next_env;
                if evaluate_in(&program, "Elixir.Config", &expression, &mut self.bindings).is_err()
                {
                    return unsupported("an unevaluable configuration binding");
                }
                continue;
            }
            if self.env.config_env.is_some()
                && name == "import_config"
                && let [file] = args
            {
                let (expression, next, next_env) = expand(file, self.state, self.env)?;
                self.state = next;
                self.env = next_env;
                let Ok(Value::Binary(bytes)) =
                    evaluate_in(&program, "Elixir.Config", &expression, &mut self.bindings)
                else {
                    return unsupported("import_config without an evaluable binary path");
                };
                let Ok(file) = std::str::from_utf8(&bytes) else {
                    return unsupported("non-UTF-8 configuration path");
                };
                return Ok(Some((file.to_owned(), self)));
            }
            if self.env.config_env.is_none() || name != "config" {
                return unsupported(format!("a configuration call to {name}"));
            }
            let (application, values) = match args {
                [Term::Atom(app), values] => (app, values.clone()),
                [Term::Atom(app), key, value] => (
                    app,
                    Term::list(vec![Term::tuple(vec![key.clone(), value.clone()])]),
                ),
                _ => return unsupported("a configuration with a dynamic application name"),
            };
            let (expression, next, next_env) = expand(&values, self.state, self.env)?;
            self.state = next;
            self.env = next_env;
            let Ok(Value::List { items, tail: None }) =
                evaluate_in(&program, "Elixir.Config", &expression, &mut self.bindings)
            else {
                return unsupported("configuration without evaluable keyword options");
            };
            let mut keys = BTreeSet::new();
            for item in items {
                let Value::Tuple(pair) = item else {
                    return unsupported("a non-pair in configuration");
                };
                let [Value::Atom(key), value] = pair.as_slice() else {
                    return unsupported("a configuration key other than an atom");
                };
                if !keys.insert(key.clone()) {
                    return unsupported("a repeated application key in one configuration call");
                }
                settings
                    .0
                    .entry((application.clone(), key.clone()))
                    .and_modify(|old| *old = merge::merge(old, value))
                    .or_insert_with(|| value.clone());
            }
        }
        Ok(None)
    }
}

impl Settings {
    /// Project settings in key order, escaped for use as literal expressions.
    pub fn entries(&self) -> Expanded<Vec<(String, String, Term)>> {
        self.0
            .iter()
            .map(|((app, key), value)| {
                let Some(term) = value.to_term() else {
                    return unsupported("application value is not a literal");
                };
                Ok((app.clone(), key.clone(), crate::attributes::quote(&term)?))
            })
            .collect()
    }

    pub(crate) fn lookup(&self, function: &str, args: &[Value]) -> Option<Evaluated<Value>> {
        let (app, key, default) = match (function, args) {
            ("compile_env", [_, Value::Atom(app), key, default]) => (app, key, Some(default)),
            ("compile_env!", [_, Value::Atom(app), key]) => (app, key, None),
            _ => return None,
        };
        Some(
            self.fetch(app, key)
                .and_then(|found| match found.or(default) {
                    Some(value) => Ok(value.clone()),
                    None => {
                        exnative_eval::unsupported("missing application setting for compile_env!")
                    }
                }),
        )
    }
}

/// Application's macros supply the caller's environment and, for the
/// two-argument form, nil as a default. Evaluate the resulting call
/// when the module body runs, like every other attribute expression.
pub(crate) fn compile_env(
    meta: &Term,
    name: &str,
    args: &[Term],
    s: ExState,
    e: Env,
) -> Expanded<Out> {
    let receiver = Term::atom("Elixir.Application");
    let dot = Term::call(
        Term::atom("."),
        meta.clone(),
        Term::list(vec![receiver.clone(), Term::atom(name)]),
    );
    let mut values = vec![Term::call(Term::atom("__ENV__"), meta.clone(), receiver)];
    values.extend_from_slice(args);
    if name == "compile_env" && args.len() == 2 {
        values.push(Term::atom("nil"));
    }
    e.counter.set(e.counter.get() + 1);
    expand(&Term::call(dot, meta.clone(), Term::list(values)), s, e)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_config_expression_uses_only_the_requested_environment() {
        let src = r#"import Config
        config :sample, :number, if(config_env() == :test, do: 2, else: 3)
        config :sample, active: false"#;
        for (env, expected) in [("test", 2), ("dev", 3)] {
            let settings = Settings::read(src, env, &Library::default()).expect("settings");
            let read = |key| {
                settings
                    .lookup(
                        "compile_env",
                        &[
                            Value::nil(),
                            Value::atom("sample"),
                            Value::atom(key),
                            Value::Int(1),
                        ],
                    )
                    .expect("call")
                    .expect("value")
                    .to_term()
            };
            assert_eq!(read("number"), Some(Term::int(expected)));
            assert_eq!(read("active"), Some(Term::atom("false")));
            assert_eq!(read("absent"), Some(Term::int(1)));
        }
    }
}
