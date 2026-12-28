//! Persisted module attributes visible during expansion. A generator
//! that requires the literal :behaviour key cannot observe other keys,
//! including the version computed from BEAM bytecode.

use exnative_syntax::term::Term;

use super::{Origin, Program, raise};
use crate::ast::{atom, list};
use crate::{Evaluated, Value, unsupported};

/// Reflection describes the public module, even when a library implements
/// an Erlang module using Elixir source.
#[derive(Debug)]
pub enum ModuleInfo {
    Elixir(Vec<String>),
    Erlang,
    Unknown,
}

impl ModuleInfo {
    fn no_info(module: &str) -> Evaluated<Value> {
        raise(
            Value::atom("undef"),
            Origin::Function {
                module: module.to_owned(),
                function: "__info__".into(),
                arity: 1,
            },
        )
    }

    pub(super) fn query(
        &self,
        module: &str,
        function: &str,
        args: &[Value],
    ) -> Option<Evaluated<Value>> {
        // The generated exports are absent from the source definitions.
        // Never let an unimplemented query masquerade as a missing export.
        Some(match (function, args) {
            ("module_info", [] | [_]) => {
                unsupported(format!("{module}.module_info/{}", args.len()))
            }
            ("__info__", [_]) if matches!(self, Self::Erlang) => Self::no_info(module),
            ("__info__", [Value::Atom(key)]) if key == "module" => Ok(Value::atom(module)),
            ("__info__", [_]) => unsupported(format!("this query to {module}.__info__/1")),
            _ => return None,
        })
    }
}

impl Program {
    /// A library implementation's own declarations need not match the
    /// pinned module it implements. Keep the public metadata separately.
    pub fn load_library(
        &mut self,
        module: &str,
        payload: &Term,
        info: ModuleInfo,
    ) -> Evaluated<()> {
        let mut loaded = super::decode_payload(payload)?;
        loaded.info = info;
        self.modules
            .insert(module.to_owned(), std::rc::Rc::new(loaded));
        Ok(())
    }

    /// Each declaration of a behaviour is a separate attribute, whose
    /// value is a singleton list. Preserve repetitions and source order.
    pub(crate) fn behaviour_attributes(&self, module: &str) -> Evaluated<Value> {
        if let Some(result) = self.host_call(module, "__info__", &[Value::atom("attributes")]) {
            return result;
        }
        let Some(loaded) = self.resolve_module(module)? else {
            return unsupported(format!(
                "a call to {module}.__info__/1, a module not loaded"
            ));
        };
        let names = match &loaded.info {
            ModuleInfo::Elixir(names) => names,
            ModuleInfo::Erlang => return ModuleInfo::no_info(module),
            ModuleInfo::Unknown => {
                return unsupported(format!("no behaviour metadata for {module}"));
            }
        };
        Ok(Value::list(
            names
                .iter()
                .map(|name| {
                    Value::tuple(vec![
                        Value::atom("behaviour"),
                        Value::list(vec![Value::atom(name)]),
                    ])
                })
                .collect(),
        ))
    }
}

pub(super) fn behaviour_names(attributes: &Term) -> Option<Vec<String>> {
    let mut names = vec![];
    for attribute in list(attributes)? {
        let Term::Tuple(fields) = attribute else {
            return None;
        };
        let [Term::Atom(key), value] = fields.as_slice() else {
            return None;
        };
        if key == "behaviour" {
            names.push(atom(value)?.to_owned());
        }
    }
    Some(names)
}

#[cfg(test)]
mod tests {
    use std::{collections::BTreeMap, rc::Rc};

    use super::*;
    use crate::{Stop, order::exactly_equal};

    fn payload(attributes: Option<Term>) -> Term {
        let mut info = vec![(Term::atom("definitions"), Term::list(vec![]))];
        if let Some(entries) = attributes {
            info.push((Term::atom("attributes"), entries));
        }
        Term::tuple(vec![
            Term::atom("elixir_v1"),
            Term::Map(info),
            Term::list(vec![]),
        ])
    }

    #[test]
    fn declarations_survive_lazy_loading_and_eager_replacement() {
        let entry = |key, value| Term::tuple(vec![Term::atom(key), Term::atom(value)]);
        let attributes = Term::list(vec![
            entry("behaviour", "Z"),
            entry("custom", "ignored"),
            entry("behaviour", "A"),
            entry("behaviour", "Z"),
        ]);
        let lazy = BTreeMap::from([("M".into(), Rc::new(payload(Some(attributes))))]);
        let mut program = Program::new().with_lazy_modules(Rc::new(lazy));
        let expected = Value::list(
            ["Z", "A", "Z"]
                .into_iter()
                .map(|name| {
                    Value::tuple(vec![
                        Value::atom("behaviour"),
                        Value::list(vec![Value::atom(name)]),
                    ])
                })
                .collect(),
        );
        let result = program.behaviour_attributes("M").expect("loaded");
        assert!(exactly_equal(&result, &expected), "{result:?}");
        assert!(matches!(
            program.call("M", "__info__", vec![Value::atom("attributes")], false),
            Err(Stop::Unsupported(_))
        ));
        program
            .load("M", &payload(Some(Term::list(vec![]))))
            .expect("loads");
        let empty = program.behaviour_attributes("M").expect("loaded");
        assert!(exactly_equal(&empty, &Value::list(vec![])));
    }

    #[test]
    fn unavailable_metadata_is_never_an_empty_list() {
        let mut program = Program::new();
        assert!(matches!(
            program.behaviour_attributes("Missing"),
            Err(Stop::Unsupported(_))
        ));
        let invalid = Term::tuple(vec![Term::atom("behaviour"), Term::int(1)]);
        for attributes in [None, Some(Term::int(0)), Some(Term::list(vec![invalid]))] {
            program.load("M", &payload(attributes)).expect("loads");
            assert!(matches!(
                program.behaviour_attributes("M"),
                Err(Stop::Unsupported(_))
            ));
        }
    }
}
