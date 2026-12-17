//! Literal Module.__info__/1 queries use the public definitions of the
//! module selected for this build, including definitions made by macros.
use super::{Term, atom, list, number, triple, tuple};
use exnative_expander::ExpandedModule;
use std::collections::BTreeMap;
use std::rc::Rc;

#[derive(Default, Clone)]
pub(super) struct Exports(BTreeMap<String, Option<Rc<Public>>>);

#[derive(Default)]
struct Public {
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
        let mut public = Self::default();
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
    pub(super) fn defines_module(&self, module: &str) -> bool {
        self.0.contains_key(module)
    }

    pub(super) fn record(&mut self, module: &ExpandedModule) {
        // An incomplete expansion still shadows the library. Leave queries
        // unresolved in that case. A known empty export list is different.
        self.0
            .insert(module.name.clone(), Public::read(module).map(Rc::new));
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
