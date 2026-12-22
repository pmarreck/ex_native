//! Literal Module.__info__/1 queries use the public definitions of the
//! module selected for this build, including definitions made by macros.
use super::{Term, atom, list, number, triple, tuple};
use exnative_expander::ExpandedModule;
use std::collections::BTreeMap;
use std::rc::Rc;

#[derive(Default, Clone)]
pub(super) struct Exports(BTreeMap<String, Option<Rc<Public>>>);

/// Persisted Erlang data is distinct from the expander's working
/// attributes. Compute the native version only for callers that ask.
pub(super) struct ErlangAttributes {
    forms: Rc<Term>,
    values: Vec<(String, Term)>,
    version: std::cell::OnceCell<Term>,
}

impl ErlangAttributes {
    pub(super) fn new(forms: Rc<Term>, values: Vec<(String, Term)>) -> Self {
        Self {
            forms,
            values,
            version: Default::default(),
        }
    }

    fn attributes(&self) -> Term {
        let mut pairs = Vec::new();
        if !self.values.iter().any(|(name, _)| name == "vsn") {
            // OTP derives its version from compiled BEAM code. ExNative
            // instead fingerprints the translated module, including any
            // macros expanded from headers, and uses a 128-bit integer.
            let version = self.version.get_or_init(|| {
                let bytes = exnative_syntax::etf::encode(&self.forms);
                let digest = exnative_expander::sha256::digest(&bytes);
                let number =
                    exnative_syntax::term::Integer::from_magnitude(false, digest[..16].to_vec());
                Term::list(vec![Term::Integer(number)])
            });
            pairs.push(("vsn", version.clone()));
        }
        pairs.extend(
            self.values
                .iter()
                .map(|(name, value)| (name.as_str(), value.clone())),
        );
        Term::keywords(pairs)
    }
}

#[derive(Default)]
struct Public {
    library: bool,
    erlang: Option<Rc<ErlangAttributes>>,
    default_exception: bool,
    functions: Vec<(String, usize)>,
    macros: Vec<(String, usize)>,
}

impl Public {
    fn read(module: &ExpandedModule) -> Option<Self> {
        let (_, Term::Map(info), _) = triple(module.payload.as_ref().ok()?)? else {
            return None;
        };
        let (_, definitions) = info
            .iter()
            .find(|(key, _)| atom(key) == Some("definitions"))?;
        let mut public = Self {
            default_exception: module.default_exception,
            ..Self::default()
        };
        for definition in list(definitions)? {
            let [signature, kind, _, _] = tuple(definition) else {
                return None;
            };
            let [Term::Atom(name), arity] = tuple(signature) else {
                return None;
            };
            let entries = match atom(kind)? {
                "def" => &mut public.functions,
                "defmacro" => &mut public.macros,
                "defp" | "defmacrop" => continue,
                _ => return None,
            };
            entries.push((name.clone(), number(arity)? as usize));
        }
        public.functions.sort();
        public.macros.sort();
        Some(public)
    }
}

impl Exports {
    pub(super) fn default_exception(&self, module: &str) -> bool {
        self.0
            .get(module)
            .and_then(Option::as_ref)
            .is_some_and(|public| public.default_exception)
    }

    /// Incomplete source modules still shadow the standard library.
    pub(super) fn exports_function(&self, module: &str, name: &str, arity: usize) -> Option<bool> {
        if let Some(public) = self.0.get(module) {
            return public
                .as_ref()
                .map(|m| m.functions.iter().any(|(n, a)| n == name && *a == arity));
        }
        exnative_expander::kernel::exports(module)
            .map(|(functions, _)| functions.contains(&(name, arity)))
    }

    pub(super) fn module_id<'a>(&self, atom: &'a str) -> std::borrow::Cow<'a, str> {
        crate::wire::module_id(atom, |name| {
            self.defines_module(name) || super::library::known_module(name)
        })
    }

    pub(super) fn defines_module(&self, module: &str) -> bool {
        self.0.contains_key(module)
    }

    pub(super) fn shadows_library(&self, module: &str) -> bool {
        self.0
            .get(module)
            .is_some_and(|entry| entry.as_ref().is_none_or(|public| !public.library))
    }

    pub(super) fn record_library(&mut self, module: &ExpandedModule) {
        self.insert(module, None, true);
    }

    pub(super) fn record(&mut self, module: &ExpandedModule) {
        self.record_source(module, None);
    }

    pub(super) fn record_source(
        &mut self,
        module: &ExpandedModule,
        attributes: Option<Rc<ErlangAttributes>>,
    ) {
        self.insert(module, attributes, false);
    }

    fn insert(
        &mut self,
        module: &ExpandedModule,
        attributes: Option<Rc<ErlangAttributes>>,
        library: bool,
    ) {
        // An incomplete expansion still shadows the library. Leave queries
        // unresolved in that case. A known empty export list is different.
        self.0.insert(
            module.name.clone(),
            Public::read(module).map(|mut public| {
                public.library = library;
                public.erlang = attributes;
                Rc::new(public)
            }),
        );
    }
    /// Fold only literal queries. In particular, never drop expressions
    /// that compute an apply receiver, its method or its arguments.
    pub(super) fn reflection<'a>(
        &self,
        module: &'a str,
        name: &str,
        args: &'a [Term],
    ) -> Result<Option<(&'a str, Term)>, String> {
        let (owner, name, args) = match (module, name, args) {
            (
                "erlang" | "Elixir.Kernel",
                "apply",
                [
                    Term::Atom(target),
                    Term::Atom(method),
                    Term::List { items, tail: None },
                ],
            ) if !self.defines_module(module) => {
                (target.as_str(), method.as_str(), items.as_slice())
            }
            _ => (module, name, args),
        };
        let value = match name {
            "__info__" => self.info(owner, args),
            "module_info" => self
                .module_info(owner, args)
                .as_ref()
                .map(exnative_expander::attributes::quote)
                .transpose()
                .map_err(|error| format!("invalid module attributes: {error:?}"))?,
            _ => None,
        };
        Ok(value.map(|value| (owner, value)))
    }

    pub(super) fn module_info(&self, module: &str, args: &[Term]) -> Option<Term> {
        let source = self.0.get(module)?.as_ref()?.erlang.as_ref()?;
        match args {
            [Term::Atom(key)] if key == "attributes" => Some(source.attributes()),
            _ => None,
        }
    }

    pub(super) fn info(&self, module: &str, args: &[Term]) -> Option<Term> {
        let [Term::Atom(key)] = args else { return None };
        let macros = match key.as_str() {
            "functions" => false,
            "macros" => true,
            _ => return None,
        };
        let signature =
            |name: &str, arity: usize| Term::tuple(vec![Term::atom(name), Term::int(arity as i64)]);
        let entries = if let Some(public) = self.0.get(module) {
            let public = public.as_ref()?;
            let entries = if macros {
                &public.macros
            } else {
                &public.functions
            };
            entries
                .iter()
                .map(|(name, n)| signature(name, *n))
                .collect()
        } else {
            let (functions, definitions) = exnative_expander::kernel::exports(module)?;
            let entries = if macros { definitions } else { functions };
            entries
                .iter()
                .map(|(name, n)| signature(name, *n))
                .collect()
        };
        Some(Term::list(entries))
    }
}

#[test]
fn literal_info_respects_source_shadowing_and_visibility() {
    use exnative_expander::Expansion;
    use std::path::Path;
    let source = r#"
    defmodule Example do
      def z(value), do: hidden(value)
      defp hidden(value), do: value
      defmacro marker(), do: :ok
      def a(), do: 1
    end
    "#;
    let file = "example.ex";
    let (forms, _) = super::parse(file, source).unwrap();
    let Expansion::Modules { mut modules, .. } =
        super::expand_file_from(&forms, file, Path::new("."), Default::default()).unwrap()
    else {
        panic!("valid module rejected");
    };
    let mut module = modules.pop().unwrap();
    let mut available = Exports::default();
    let query = |key| [Term::atom(key)];
    let signature = |name, arity| Term::tuple(vec![Term::atom(name), Term::int(arity)]);
    let functions = query("functions");
    assert!(available.info("Elixir.Enum", &functions).is_some());
    module.name = "Elixir.Enum".into();
    available.record(&module);
    assert_eq!(
        available.info("Elixir.Enum", &functions),
        Some(Term::list(vec![signature("a", 0), signature("z", 1)])),
    );
    assert_eq!(
        available.info("Elixir.Enum", &query("macros")),
        Some(Term::list(vec![signature("marker", 0)])),
    );
    assert_eq!(available.info("Elixir.Enum", &query("attributes")), None);
    assert_eq!(available.info("erlang", &functions), None);
    assert_eq!(available.info("Elixir.Missing", &functions), None);
}

#[test]
fn only_the_generated_exception_constructor_can_be_inlined() {
    let file = "failure.ex";
    let (forms, _) = super::parse(
        file,
        r#"
        defmodule DefaultFailure do
          defexception [:message]
        end
        defmodule CustomFailure do
          defexception [:message]
          def exception(_), do: %DefaultFailure{message: "overridden"}
        end
    "#,
    )
    .unwrap();
    let exnative_expander::Expansion::Modules { modules, .. } =
        super::expand_file_from(&forms, file, std::path::Path::new("."), Default::default())
            .unwrap()
    else {
        panic!("exceptions rejected");
    };
    let mut exports = Exports::default();
    for module in modules {
        assert!(module.payload.is_ok());
        exports.record(&module);
    }
    assert!(exports.default_exception("Elixir.DefaultFailure"));
    assert!(exports.defines_module("Elixir.CustomFailure"));
    assert!(!exports.default_exception("Elixir.CustomFailure"));
}

#[test]
fn attribute_queries_preserve_data_and_skip_unused_versions() {
    let values = vec![
        ("import_lib".to_owned(), Term::list(vec![Term::int(97)])),
        ("vsn".to_owned(), Term::list(vec![Term::int(2)])),
        ("import_lib".to_owned(), Term::list(vec![Term::int(98)])),
    ];
    let source = Rc::new(ErlangAttributes::new(
        Rc::new(Term::atom("body")),
        values.clone(),
    ));
    let mut exports = Exports::default();
    exports.0.insert(
        "sample".into(),
        Some(Rc::new(Public {
            erlang: Some(source.clone()),
            ..Public::default()
        })),
    );
    let key = Term::atom("attributes");
    let expected = Term::keywords(
        values
            .iter()
            .map(|(k, v)| (k.as_str(), v.clone()))
            .collect(),
    );
    let direct = exports
        .reflection("sample", "module_info", std::slice::from_ref(&key))
        .unwrap();
    assert_eq!(direct, Some(("sample", expected)));
    let mut args = [
        Term::atom("sample"),
        Term::atom("module_info"),
        Term::list(vec![key.clone()]),
    ];
    assert_eq!(
        exports.reflection("erlang", "apply", &args).unwrap(),
        direct
    );
    assert!(source.version.get().is_none());
    args[2] = Term::list(vec![Term::call(
        Term::atom("effect"),
        Term::list(vec![]),
        Term::list(vec![]),
    )]);
    assert!(
        exports
            .reflection("erlang", "apply", &args)
            .unwrap()
            .is_none()
    );
    assert!(
        exports
            .reflection("other", "module_info", &[key])
            .unwrap()
            .is_none()
    );
}

#[test]
fn default_version_depends_on_the_translated_body() {
    let version = |body| ErlangAttributes::new(Rc::new(Term::atom(body)), vec![]).attributes();
    assert_eq!(version("same"), version("same"));
    assert_ne!(version("first"), version("second"));
}
