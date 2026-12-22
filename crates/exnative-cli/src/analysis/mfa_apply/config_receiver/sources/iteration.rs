//! Keep the list parameter and the field selector separate. The caller
//! can supply both through any number of forwarding functions.
use super::projection::{Ordinal, Pick, View};
use super::{Key, Paths, Position, Selection, Source, Sources, Test, resolve_removed};
use crate::shapes::TypeKey;
use std::collections::BTreeSet;

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(in super::super) enum Items {
    Pairs(Selection),
    Selected(Selection, View, Pick),
    Values(View, Pick),
}

impl Source {
    pub(in super::super) fn values(items: Sources) -> Sources {
        Self::elements(None, items)
    }

    pub(in super::super) fn elements(row: Option<Ordinal>, items: Sources) -> Sources {
        items
            .into_iter()
            .filter_map(|item| match item {
                Self::Values(..) | Self::Unknown => None,
                _ => Some(Self::Values(row, Box::new(item))),
            })
            .collect()
    }

    // A projection can be written inside a helper before its caller
    // supplies the list. Carry the atom layout through any forwarding.
    pub(super) fn with_fallback(values: Sources, fallback: Option<TypeKey>) -> Sources {
        let Some(ty) = fallback else { return values };
        if values.is_empty() {
            return Sources::from([Self::Stored(ty, None)]);
        }
        values
            .into_iter()
            .map(|item| item.atom_projection(ty))
            .collect()
    }

    pub(in super::super) fn atom_projection(self, ty: TypeKey) -> Self {
        match self {
            Self::ItemParameter(i, prefix, selector, None) => {
                Self::ItemParameter(i, prefix, selector, Some(ty))
            }
            other => other,
        }
    }

    // Keyword.get_values counts occurrences of the selected key. An
    // intervening label occupies a physical row but no output slot.
    pub(super) fn selected(&self, view: &View, end: Pick, paths: &Paths) -> Option<Self> {
        if view.complete() && end == Pick::All {
            return Some(self.clone());
        }
        match self {
            Self::Guarded(tests, inner) => inner
                .selected(view, end, paths)?
                .try_guarded(tests.iter().cloned()),
            Self::Cell(index, Some(Position::Every(depth)), path, site) => {
                let position = match (end, view.reversed) {
                    (Pick::FromEnd(1), false) | (Pick::First, true) if view.complete() => {
                        let Some(bit) = Position::collected_bit(*depth) else {
                            return Some(Self::Unknown);
                        };
                        Some(Position::Collected(bit))
                    }
                    (Pick::First, false) | (Pick::FromEnd(1), true) if view.complete() => None,
                    _ => Some(Position::Every(*depth)),
                };
                Some(Self::Cell(*index, position, path.clone(), *site))
            }
            Self::Cell(index, Some(Position::Row(row)), path, _) => {
                // Positions count all rows, including other keys. Only
                // compare duplicates within the same list alternative.
                let (key, prefix) = path.split_last()?;
                let prefix = prefix
                    .iter()
                    .map(Selection::literal)
                    .collect::<Option<Vec<_>>>()?;
                let mut i = *row;
                for group in paths.orders(*index, &prefix)? {
                    if i < group.len() {
                        let name = key.literal()?;
                        let rank = group[..i].iter().filter(|k| *k == &name).count();
                        let count = rank + group[i..].iter().filter(|k| *k == &name).count();
                        return end
                            .includes(Ordinal::new(rank, count), view)
                            .then(|| self.clone());
                    }
                    i -= group.len();
                }
                None
            }
            // The helper can select an endpoint before its caller
            // supplies the keyword list.
            Self::ItemParameter(index, path, Items::Pairs(field), fallback) => {
                Some(Self::ItemParameter(
                    *index,
                    path.clone(),
                    Items::Selected(field.clone(), view.clone(), end),
                    *fallback,
                ))
            }
            _ => Some(self.clone()),
        }
    }

    pub(super) fn items_in_caller(
        roots: &Sources,
        selector: &Items,
        args: &[Sources],
        paths: &Paths,
    ) -> Sources {
        let (selector, view, end) = match selector {
            Items::Values(view, end) => {
                return Self::selected_items(roots, view.clone(), *end, paths);
            }
            Items::Pairs(field) => (field, View::default(), Pick::All),
            Items::Selected(field, view, end) => (field, view.clone(), *end),
        };
        let field = selector.in_caller(args);
        let mut values = Sources::new();
        for root in roots {
            root.matching_rows(&field, paths, &mut values);
        }
        if view.complete() && end == Pick::All {
            return values;
        }
        values
            .iter()
            .filter_map(|v| v.selected(&view, end, paths))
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

    fn at_row(&self, row: usize) -> bool {
        match self {
            Self::Guarded(_, inner) => inner.at_row(row),
            Self::Cell(_, Some(Position::Row(i) | Position::RowCollected(i, _)), _, _) => *i == row,
            _ => false,
        }
    }

    pub(super) fn matching_rows(&self, field: &Selection, paths: &Paths, values: &mut Sources) {
        // Keyword.put removes every previous occurrence and prepends a
        // value. The new value can itself come from another setting.
        match self {
            Self::Window(view, inner) => {
                let mut rows = Sources::new();
                inner.matching_rows(field, paths, &mut rows);
                let (base, removed) = match inner.as_ref() {
                    Self::Without(root, removed, _) => (root.as_ref(), Some(removed)),
                    other => (other, None),
                };
                if let Self::Cell(index, None, path, _) = base
                    && path.is_empty()
                    && let Some(groups) = paths.orders(*index, &[])
                    && removed
                        .is_none_or(|keys| keys.iter().all(|key| matches!(key, Key::Literal(_))))
                {
                    let mut offset = 0;
                    for group in groups {
                        let kept: Vec<_> = group
                            .iter()
                            .enumerate()
                            .filter(|(_, name)| {
                                removed.is_none_or(|keys| {
                                    !keys.contains(&Key::Literal((*name).clone()))
                                })
                            })
                            .collect();
                        for (i, (index, _)) in kept.iter().enumerate() {
                            if view.position(Ordinal::new(i, kept.len())).is_some() {
                                continue;
                            }
                            rows.retain(|row| !row.at_row(offset + index));
                        }
                        offset += group.len();
                    }
                }
                values.extend(rows);
                return;
            }
            Self::Without(inner, removed, _) => {
                let mut selector = field.clone();
                selector.removed.extend(removed.iter().cloned());
                inner.matching_rows(&selector, paths, values);
                return;
            }
            Self::Guarded(tests, inner) => {
                let mut rows = Sources::new();
                inner.matching_rows(field, paths, &mut rows);
                values.extend(
                    rows.into_iter()
                        .filter_map(|v| v.try_guarded(tests.iter().cloned())),
                );
                return;
            }
            // get_all_env/1 already identifies the cell of each
            // {setting, value} pair. Match the setting here, before
            // the comprehension projects the value from its pair.
            Self::Entry(cell, setting, keys, site) if keys.is_empty() => {
                let key = Key::Literal(setting.clone());
                values.extend(
                    Self::Cell(*cell, None, Vec::new(), Some(*site)).try_guarded(field.tests(&key)),
                );
                return;
            }
            Self::Member(key, _, value, _) => {
                if !key.removed.contains(&field.key) {
                    values.extend(value.as_ref().clone().try_guarded(field.tests(&key.key)));
                }
                return;
            }
            _ => (),
        }
        if let Self::Parameter(index, prefix) = self {
            values.insert(Self::ItemParameter(
                *index,
                prefix.clone(),
                Items::Pairs(field.clone()),
                None,
            ));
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
                values.extend(
                    row.project(key.clone(), paths)
                        .and_then(|v| v.try_guarded(field.tests(&key))),
                );
            }
        } else {
            let row = Self::Cell(
                *index,
                Some(Position::Every(path.len())),
                path.clone(),
                *site,
            );
            values.extend(row.project_without(field.key.clone(), field.removed.clone(), paths));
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
        if super::super::slot_index(field).is_some() {
            return matches!(&self.key, Key::Literal(name) if name == field);
        }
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
