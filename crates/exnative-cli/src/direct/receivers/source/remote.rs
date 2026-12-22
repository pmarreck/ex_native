//! Index alias tokens within one file, after expansion has resolved them.
//! Most files have no remote calls as field keys. Build the reverse
//! index only on first use, and drop it with the argument sites.
use super::{BTreeMap, Position, References};
use std::cell::OnceCell;
use std::rc::Rc;

#[derive(Default)]
pub(super) struct RemoteAliases(OnceCell<BTreeMap<Position, Vec<Rc<str>>>>);

impl RemoteAliases {
    pub(super) fn at(&self, position: Position, refs: &References) -> &[Rc<str>] {
        self.0
            .get_or_init(|| {
                let mut sites = BTreeMap::<_, Vec<Rc<str>>>::new();
                for (module, facts) in &refs.source.modules {
                    let mut name: Option<Rc<str>> = None;
                    for fact in facts {
                        if fact.assumed || fact.typespec {
                            continue;
                        }
                        let names = sites.entry((fact.line, fact.column)).or_default();
                        // The same token can have several facts. Keep each
                        // distinct resolution, in the original module order.
                        if names.last().is_none_or(|n| n.as_ref() != module) {
                            names.push(
                                name.get_or_insert_with(|| Rc::from(module.as_str()))
                                    .clone(),
                            );
                        }
                    }
                }
                sites
            })
            .get(&position)
            .map_or(&[], Vec::as_slice)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use exnative_syntax::aliases::{Role, table::Fact};

    #[test]
    fn remote_lookup_visits_only_candidates_at_the_receiver() {
        let mut refs = References::default();
        let fact = Fact {
            file: 0,
            line: 4,
            column: 8,
            role: Role::Call,
            site: Some((4, 17)),
            assumed: false,
            typespec: false,
            template: false,
        };
        for line in 10..1034 {
            refs.source.modules.insert(
                format!("Elixir.Other{line}"),
                vec![Fact {
                    line,
                    ..fact.clone()
                }],
            );
        }
        for (module, facts) in [
            ("Elixir.Map", vec![fact.clone(), fact.clone()]),
            ("Elixir.Maps", vec![fact.clone()]),
            (
                "Elixir.MacroAlias",
                vec![Fact {
                    assumed: true,
                    ..fact.clone()
                }],
            ),
            (
                "Elixir.Type",
                vec![Fact {
                    typespec: true,
                    ..fact
                }],
            ),
        ] {
            refs.source.modules.insert(module.into(), facts);
        }
        let index = RemoteAliases::default();
        let names = index.at((4, 8), &refs);
        assert_eq!(
            names.iter().map(AsRef::as_ref).collect::<Vec<&str>>(),
            ["Elixir.Map", "Elixir.Maps"]
        );
        assert!(index.at((4, 17), &refs).is_empty());
        assert_eq!(index.at((520, 8), &refs).len(), 1);
        assert!(std::ptr::eq(names, index.at((4, 8), &refs)));
    }
}
