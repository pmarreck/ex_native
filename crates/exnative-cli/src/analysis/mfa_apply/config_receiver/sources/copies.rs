//! An environment write can forward a whole setting or a selected
//! field from another one. Resolve the destination selection against
//! each source before checking the original aliases and atom domain.
use super::{Key, Path, Paths, Position, Selection, Side, Source, Sources};
use std::collections::BTreeSet;

impl Source {
    pub(in super::super) fn copied_cell(&self) -> Option<usize> {
        match self {
            Self::Cell(cell, ..) | Self::Entry(cell, ..) => Some(*cell),
            Self::Member(_, _, inner, _) | Self::Without(inner, _) => inner.copied_cell(),
            _ => None,
        }
    }

    pub(super) fn copied_receivers(&self, paths: &Paths) -> BTreeSet<(usize, Path)> {
        let mut reached = BTreeSet::new();
        let mut seen = Sources::new();
        let mut pending = Sources::from([self.clone()]);
        // A cycle of copies can only revisit an existing source and
        // projection. project_without bounds projection depth.
        while let Some(current) = pending.pop_first() {
            if !seen.insert(current.clone()) {
                continue;
            }
            reached.extend(current.direct_receivers(paths));
            let (cell, keys, collected) = match &current {
                Self::Via(inner) => {
                    pending.insert(*inner.clone());
                    continue;
                }
                Self::Cell(cell, position, keys, _) => (
                    cell,
                    keys.as_slice(),
                    matches!(position, Some(Position::Collected)),
                ),
                Self::Entry(cell, name, keys)
                    if !keys.is_empty() && keys[0].literal().as_ref() == Some(name) =>
                {
                    (cell, &keys[1..], false)
                }
                _ => continue,
            };
            if keys.iter().any(|k| matches!(k.key, Key::Parameter(_))) {
                continue;
            }
            for value in paths.copies.get(cell).into_iter().flatten() {
                let mut incoming = Sources::from([value.clone()]);
                for (depth, key) in keys.iter().enumerate() {
                    incoming = incoming
                        .into_iter()
                        .flat_map(|source| source.copied_field(key, collected && depth == 0, paths))
                        .collect();
                }
                pending.extend(incoming);
            }
        }
        reached
    }

    fn copied_field(&self, field: &Selection, collected: bool, paths: &Paths) -> Sources {
        if let Self::Member(name, _, _, side) = self {
            if field.removed.contains(name)
                || *side == Side::Each
                || (collected && *side == Side::First)
            {
                return Sources::new();
            }
            if collected {
                return Sources::from([self
                    .clone()
                    .on_side(Side::Both)
                    .project(field.key.clone(), paths)]);
            }
        }
        if collected && let Self::Cell(index, None, prefix, site) = self {
            // Map.new consumes the last duplicate in each possible order.
            if let Some(keys) = prefix
                .iter()
                .map(Selection::literal)
                .collect::<Option<Vec<_>>>()
                && let Some(orders) = paths.orders(*index, &keys)
            {
                let mut rows = Sources::new();
                let mut offset = 0;
                for order in orders {
                    let mut seen = BTreeSet::new();
                    for (i, name) in order.iter().enumerate().rev() {
                        let key = Key::Literal(name.clone());
                        if (field.key == Key::Any || field.key == key)
                            && seen.insert(name)
                            && !field.removed.contains(&key)
                        {
                            rows.insert(
                                Self::Cell(
                                    *index,
                                    Some(Position::Row(offset + i)),
                                    prefix.clone(),
                                    *site,
                                )
                                .project(key, paths),
                            );
                        }
                    }
                    offset += order.len();
                }
                return rows;
            }
            return Sources::from([Self::Cell(
                *index,
                Some(Position::Collected),
                prefix.clone(),
                *site,
            )
            .project_without(field.key.clone(), field.removed.clone(), paths)]);
        }
        Sources::from([self.project_without(field.key.clone(), field.removed.clone(), paths)])
    }
}
