//! Compile-time application settings for one Mix project. Evaluate
//! configuration with the independent interpreter. Never read the
//! machine's own Mix environment or another project's application state.

mod access;
mod file;
mod merge;
pub use file::{ConfigFile, ConfigStep};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use exnative_eval::{Evaluated, Value};
use exnative_syntax::parse::{Options, string_to_quoted};
use exnative_syntax::term::Term;

use crate::expand::{Out, expand};
use crate::library::Library;
use crate::state::{Env, ExState};
use crate::{Expanded, Stop, unsupported};

type Values = BTreeMap<(String, String), Value>;

#[derive(Debug, Default)]
pub struct Settings {
    configured: Values,
    environment: Option<String>,
    packages: Vec<(String, String, String)>,
    project_root: Option<std::path::PathBuf>,
    // A compiler process can cache values with Application.put_env/3.
    // Only configured values belong in the runtime application defaults.
    writes: RefCell<Rc<Values>>,
}

impl Settings {
    pub fn with_environment(mut self, environment: String) -> Self {
        self.environment = Some(environment);
        self
    }

    pub fn environment(&self) -> Option<&str> {
        self.environment.as_deref()
    }

    pub fn with_packages(mut self, packages: Vec<(String, String, String)>) -> Self {
        self.packages = packages;
        self
    }

    /// The entry project's canonical directory. Compiling an umbrella
    /// child directly uses that child's root, even for shared dependencies.
    pub fn with_project_root(mut self, root: &std::path::Path) -> Self {
        self.project_root = Some(root.to_owned());
        self
    }

    fn package(&self, file: &str) -> Option<&(String, String, String)> {
        self.packages
            .iter()
            .filter(|(root, _, _)| std::path::Path::new(file).starts_with(root))
            .max_by_key(|(root, _, _)| root.len())
    }

    pub fn package_for(&self, file: &str) -> Option<(&str, &str)> {
        self.package(file)
            .map(|(_, app, ver)| (app.as_str(), ver.as_str()))
    }

    pub(crate) fn package_root(&self, file: &str) -> Option<&std::path::Path> {
        self.package(file).map(|(root, _, _)| root.as_ref())
    }

    // A sibling dependency is outside the compiling package. Keep its
    // project-relative path in a frame instead of embedding the build root.
    pub(crate) fn project_relative(&self, file: &str) -> Option<String> {
        let path = std::path::Path::new(file);
        if !path.is_absolute() {
            return None;
        }
        // Leave external library locations such as GenServer alone.
        let (package, app, _) = self.package(file)?;
        let root = self.project_root.as_deref().unwrap_or(package.as_ref());
        let mut prefix = std::path::PathBuf::new();
        for base in root.ancestors() {
            if base.parent().is_none() || base == std::path::Path::new("/nix/store") {
                break;
            }
            if let Ok(tail) = path.strip_prefix(base) {
                return prefix.join(tail).to_str().map(str::to_owned);
            }
            prefix.push("..");
        }
        // No shared project directory or volume. Avoid embedding a
        // machine-specific checkout path or a Nix store reference.
        let tail = path.strip_prefix(package).ok()?;
        std::path::Path::new(app)
            .join(tail)
            .to_str()
            .map(str::to_owned)
    }

    /// Mix compiles each dependency in its own directory. A relative
    /// resource belongs to the package containing the source being compiled.
    pub(crate) fn resource<'a>(&self, file: &str, path: &'a str) -> std::borrow::Cow<'a, str> {
        if !path.starts_with('/')
            && let Some((root, _, _)) = self.package(file)
        {
            return format!("{root}/{path}").into();
        }
        path.into()
    }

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
        if input.evaluate(&mut settings, |_| {})?.is_some() {
            return unsupported("import_config without a project loader");
        }
        Ok(settings)
    }
}

impl Settings {
    /// Project settings in key order, escaped for use as literal expressions.
    pub fn entries(&self) -> Expanded<Vec<(String, String, Term)>> {
        self.configured
            .iter()
            .map(|((app, key), value)| {
                let Some(term) = value.to_term() else {
                    return unsupported("application value is not a literal");
                };
                Ok((app.clone(), key.clone(), crate::attributes::quote(&term)?))
            })
            .collect()
    }

    /// A source may be retried after a dependency becomes available. Keep a
    /// cheap snapshot until we know all its modules expanded successfully.
    pub(crate) fn snapshot(&self) -> Rc<Values> {
        self.writes.borrow().clone()
    }

    pub(crate) fn restore(&self, snapshot: Rc<Values>) {
        *self.writes.borrow_mut() = snapshot;
    }

    pub(crate) fn lookup(&self, function: &str, args: &[Value]) -> Option<Evaluated<Value>> {
        match (function, args) {
            ("put_env", [Value::Atom(app), Value::Atom(key), value]) => {
                Rc::make_mut(&mut self.writes.borrow_mut())
                    .insert((app.clone(), key.clone()), value.clone());
                Some(Ok(Value::atom("ok")))
            }
            ("compile_env", [_, Value::Atom(app), key, default]) => Some(
                self.fetch(app, key)
                    .map(|found| found.unwrap_or_else(|| default.clone())),
            ),
            ("compile_env!", [_, Value::Atom(app), key]) => {
                Some(self.fetch(app, key).and_then(|found| match found {
                    Some(value) => Ok(value),
                    None => {
                        exnative_eval::unsupported("missing application setting for compile_env!")
                    }
                }))
            }
            ("get_env", [Value::Atom(app), key]) => Some(
                self.fetch(app, key)
                    .map(|found| found.unwrap_or_else(Value::nil)),
            ),
            ("get_env", [Value::Atom(app), key, default]) => Some(
                self.fetch(app, key)
                    .map(|found| found.unwrap_or_else(|| default.clone())),
            ),
            ("fetch_env", [Value::Atom(app), key]) => {
                Some(self.fetch(app, key).map(|found| match found {
                    Some(value) => Value::tuple(vec![Value::atom("ok"), value]),
                    None => Value::atom("error"),
                }))
            }
            ("fetch_env!", [Value::Atom(app), key]) => {
                Some(self.fetch(app, key).and_then(|found| match found {
                    Some(value) => Ok(value),
                    None => {
                        exnative_eval::unsupported("missing application setting for fetch_env!")
                    }
                }))
            }
            ("app_dir", [Value::Atom(app), rest @ ..]) => {
                let (root, _, _) = self.packages.iter().find(|(_, name, _)| name == app)?;
                let parts = match rest {
                    [] | [Value::Binary(_)] => rest,
                    [Value::List { items, tail: None }] => items.as_slice(),
                    _ => return None,
                };
                Some(exnative_eval::join_under(root.as_bytes(), parts))
            }
            _ => None,
        }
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
    fn a_sibling_macro_keeps_its_dependency_directory_in_frames() {
        let settings = Settings::default()
            .with_project_root(std::path::Path::new("/work/app"))
            .with_packages(vec![
                ("/work/app/deps/a".into(), "a".into(), "1".into()),
                ("/work/app".into(), "app".into(), "1".into()),
                ("/work/app/deps/b".into(), "b".into(), "1".into()),
                ("/work/shared".into(), "shared".into(), "1".into()),
                (
                    "/nix/store/hash-source".into(),
                    "catalog".into(),
                    "1".into(),
                ),
            ]);
        let cwd = settings
            .package_root("/work/app/deps/a/lib/client.ex")
            .unwrap();
        let provider = "/work/app/deps/b/lib/provider.ex";
        assert_eq!(cwd, std::path::Path::new("/work/app/deps/a"));
        assert!(std::path::Path::new(provider).strip_prefix(cwd).is_err());
        assert_eq!(
            settings.project_relative(provider).as_deref(),
            Some("deps/b/lib/provider.ex")
        );
        assert_eq!(
            settings
                .project_relative("/work/shared/lib/shared.ex")
                .as_deref(),
            Some("../shared/lib/shared.ex")
        );
        assert_eq!(
            settings
                .project_relative("/nix/store/hash-source/lib/page.ex")
                .as_deref(),
            Some("catalog/lib/page.ex")
        );
        assert_eq!(settings.project_relative("lib/client.ex"), None);
        assert_eq!(settings.project_relative("/application/external.ex"), None);
    }

    #[test]
    fn application_asset_paths_join_segments_under_the_loaded_package() {
        let settings = Settings::default().with_packages(vec![(
            "deps/view".into(),
            "view".into(),
            "1.0".into(),
        )]);
        let binary = |text: &str| Value::Binary(text.as_bytes().to_vec());
        let asset = Value::list(vec![binary("priv"), binary("static"), binary("view.js")]);
        for (arg, expected) in [
            (asset, "deps/view/priv/static/view.js"),
            (Value::list(vec![]), "deps/view"),
            (binary("/priv/static/"), "deps/view/priv/static"),
            (
                Value::list(vec![binary("priv"), Value::list(vec![Value::Int(233)])]),
                "deps/view/priv/é",
            ),
            (
                Value::list(vec![binary("a//b/"), binary("./c/")]),
                "deps/view/a//b/./c",
            ),
        ] {
            let path = settings
                .lookup("app_dir", &[Value::atom("view"), arg])
                .unwrap()
                .unwrap();
            assert_eq!(path.to_term(), binary(expected).to_term());
        }
        assert!(
            settings
                .lookup("app_dir", &[Value::atom("missing")])
                .is_none()
        );
    }
    #[test]
    fn guarded_config_clauses_use_local_bindings_and_stop_at_the_first_match() {
        let source = r#"
        import Config
        target = :host
        selected = :outer
        case {config_env(), config_target()} do
          {selected, ^target} when is_integer(selected) ->
            import_config "failed-guard.exs"
          {selected, ^target} ->
            cond do
              selected == :test -> config :sample, :inside, selected
              true -> import_config "not-selected.exs"
            end
          _ -> import_config "not-selected.exs"
        end
        config :sample, :after, selected
        "#;
        let settings = Settings::read(source, "test", &Library::default()).unwrap();
        assert_eq!(
            settings.entries().unwrap(),
            vec![
                ("sample".into(), "after".into(), Term::atom("outer")),
                ("sample".into(), "inside".into(), Term::atom("test"))
            ]
        );
    }

    #[test]
    fn unmatched_configuration_clauses_are_not_empty_writes() {
        for source in [
            "import Config\ncase :a do\n :b -> config :sample, k: 1\nend",
            "import Config\ncond do\n nil -> config :sample, k: 1\nend",
        ] {
            assert!(matches!(Settings::read(source, "dev", &Library::default()),
                Err(Stop::Unsupported(reason)) if reason == "no configuration clause matched"));
        }
    }

    #[test]
    fn only_selected_config_statements_write_and_branch_bindings_do_not_escape() {
        let source = r#"
        import Config, warn: false
        app = :sample
        key = :before
        if config_env() == :test do
          key = :inside
          unless nil do
            config app, key, 2
          else
            import_config "not-read.exs"
          end
        else
          import_config "not-read.exs"
        end
        config app, key, 3
        "#;
        let settings = Settings::read(source, "test", &Library::default()).unwrap();
        assert_eq!(
            settings.entries().unwrap(),
            vec![
                ("sample".into(), "before".into(), Term::int(3)),
                ("sample".into(), "inside".into(), Term::int(2))
            ]
        );
        assert!(Settings::read(source, "dev", &Library::default()).is_err());
    }

    #[test]
    fn reject_invalid_evaluated_destinations_and_import_options() {
        for source in [
            "import Config\napp = 1\nconfig app, k: 1",
            "import Config\nk = 1\nconfig :sample, k, 1",
            "import Config, warn: 1\nconfig :sample, k: 1",
            "import Config\nif true, do: :ok, typo: :ok",
        ] {
            assert!(
                Settings::read(source, "dev", &Library::default()).is_err(),
                "{source}"
            );
        }
    }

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
