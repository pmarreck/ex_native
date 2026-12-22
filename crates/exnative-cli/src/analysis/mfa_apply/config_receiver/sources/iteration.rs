//! Keep the list parameter and the field selector separate. The caller
//! can supply both through any number of forwarding functions.
use super::{Key, Paths, Position, Selection, Source, Sources, Test, resolve_removed};
use std::collections::BTreeSet;

impl Source {
    pub(in super::super) fn values(items: Sources) -> Sources {
        items
            .into_iter()
            .filter_map(|item| match item {
                Self::Values(_) | Self::Unknown => None,
                _ => Some(Self::Values(Box::new(item))),
            })
            .collect()
    }

    pub(in super::super) fn matching_values(
        roots: &Sources,
        selectors: &Sources,
        exclude: bool,
        paths: &Paths,
    ) -> Sources {
        let mut values = Sources::new();
        for selector in selectors {
            let key = selector.key();
            let field = if exclude {
                let mut removed = BTreeSet::new();
                if key != Key::Any {
                    removed.insert(key);
                }
                Selection {
                    key: Key::Any,
                    removed,
                }
            } else {
                Selection {
                    key,
                    removed: BTreeSet::new(),
                }
            };
            for root in roots {
                root.matching_rows(&field, paths, &mut values);
            }
        }
        values
    }

    pub(super) fn matching_rows(&self, field: &Selection, paths: &Paths, values: &mut Sources) {
        // Keyword.put removes every previous occurrence and prepends a
        // value. The new value can itself come from another setting.
        match self {
            Self::Without(inner, removed) => {
                let mut selector = field.clone();
                selector.removed.extend(removed.iter().cloned());
                inner.matching_rows(&selector, paths, values);
                return;
            }
            Self::Guarded(tests, inner) => {
                let mut rows = Sources::new();
                inner.matching_rows(field, paths, &mut rows);
                values.extend(rows.into_iter().map(|v| v.guarded(tests.iter().cloned())));
                return;
            }
            Self::Member(key, _, value, _) => {
                values.insert(value.as_ref().clone().guarded(field.tests(key)));
                return;
            }
            _ => (),
        }
        if let Self::Parameter(index, prefix) = self {
            values.insert(Self::EveryParameter(*index, prefix.clone(), field.clone()));
            return;
        }
        let Self::Cell(index, None, path, site) = self else {
            return;
        };
        let prefix = path
            .iter()
            .map(Selection::literal)
            .collect::<Option<Vec<_>>>();
        if let Some(orders) = prefix.and_then(|keys| paths.orders(*index, &keys)) {
            for (i, name) in orders.into_iter().flatten().enumerate() {
                let row = Self::Cell(*index, Some(Position::Row(i)), path.clone(), *site);
                let key = Key::Literal(name.clone());
                values.insert(row.project(key.clone(), paths).guarded(field.tests(&key)));
            }
        } else {
            let row = Self::Cell(*index, Some(Position::Every), path.clone(), *site);
            values.insert(row.project_without(field.key.clone(), field.removed.clone(), paths));
        }
    }
}
impl Selection {
    fn tests(&self, key: &Key) -> impl Iterator<Item = Test> {
        std::iter::once(Test(key.clone(), self.key.clone(), true)).chain(
            self.removed
                .iter()
                .map(|k| Test(key.clone(), k.clone(), false)),
        )
    }

    pub(in super::super) fn unresolved(&self) -> bool {
        matches!(self.key, Key::Parameter(_))
            || self
                .removed
                .iter()
                .any(|key| matches!(key, Key::Parameter(_)))
    }

    pub(in super::super) fn may_read(&self, field: &str) -> bool {
        !matches!(&self.key, Key::Literal(name) if name != field)
            && !self
                .removed
                .iter()
                .any(|k| matches!(k, Key::Literal(name) if name == field))
    }

    pub(super) fn in_caller(&self, args: &[Sources]) -> Self {
        Self {
            key: self.key.in_caller(args),
            removed: resolve_removed(&self.removed, args),
        }
    }
}
