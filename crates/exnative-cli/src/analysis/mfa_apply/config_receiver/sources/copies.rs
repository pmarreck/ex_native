//! An environment write can forward a whole setting or a selected
//! field from another one. Resolve the destination selection against
//! each source before checking the original aliases and atom domain.
use super::{Key, Path, Paths, Position, Selection, Side, Source, Sources};
use std::collections::BTreeSet;

impl Source {
    pub(in super::super) fn copied_root(&self) -> Option<&Self> {
        match self {
            Self::Cell(..) | Self::Entry(..) => Some(self),
            Self::Member(_, _, inner, _) | Self::Without(inner, ..) => inner.copied_root(),
            _ => None,
        }
    }

    // A put forwards the other fields of a whole setting. Exclusions
    // on a nested projection do not remove keys of the outer setting.
    pub(in super::super) fn copied_fields(&self) -> Option<Selection> {
        if let Self::Without(root, removed, true) = self
            && matches!(root.as_ref(), Self::Cell(_, None, keys, _) if keys.is_empty())
            && removed.iter().all(|key| matches!(key, Key::Literal(_)))
        {
            return Some(Selection {
                key: Key::Any,
                removed: removed.clone(),
            });
        }
        None
    }

    pub(in super::super) fn copied_cell(&self) -> Option<usize> {
        match self.copied_root()? {
            Self::Cell(cell, ..) | Self::Entry(cell, ..) => Some(*cell),
            _ => unreachable!(),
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
            let (cell, keys, position) = match &current {
                Self::Via(inner) => {
                    pending.insert(*inner.clone());
                    continue;
                }
                Self::Cell(cell, position, keys, _) => (cell, keys.as_slice(), *position),
                Self::Entry(cell, name, keys, _)
                    if !keys.is_empty() && keys[0].literal().as_ref() == Some(name) =>
                {
                    (cell, &keys[1..], None)
                }
                _ => continue,
            };
            if keys.iter().any(|k| matches!(k.key, Key::Parameter(_))) {
                continue;
            }
            for (value, fields) in paths.copies.get(cell).into_iter().flatten() {
                // Positional projections already followed a restored
                // list to its original rows. Replaying it as a keyword
                // lookup would lose the selected position and getter.
                if matches!(position, Some(Position::Row(_)))
                    && paths.row_sources.contains_key(cell)
                    && matches!(value, Self::Cell(from, None, path, _) if from == cell && path.is_empty())
                {
                    continue;
                }
                if let Some(fields) = fields
                    && let Some(key) = keys.first().and_then(Selection::literal)
                    && !fields.iter().any(|field| field.may_read(&key))
                {
                    continue;
                }
                let mut incoming = Sources::from([value.clone()]);
                for (depth, key) in keys.iter().enumerate() {
                    incoming = incoming
                        .into_iter()
                        .flat_map(|source| {
                            source.copied_field(
                                key,
                                if depth == 0 { position } else { None },
                                paths,
                            )
                        })
                        .collect();
                }
                pending.extend(incoming);
            }
        }
        reached
    }

    fn copied_field(
        &self,
        field: &Selection,
        position: Option<Position>,
        paths: &Paths,
    ) -> Sources {
        if position == Some(Position::Every) {
            // A copied middle value is invisible to endpoint lookups.
            // A loop must still check the original setting it came from.
            let mut rows = Sources::new();
            self.matching_rows(field, paths, &mut rows);
            return rows;
        }
        let collected = position == Some(Position::Collected);
        if let Self::Member(name, _, _, side) = self {
            if field.removed.contains(&name.key)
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
