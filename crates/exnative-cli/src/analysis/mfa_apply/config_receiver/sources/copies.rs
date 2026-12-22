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
                if matches!(
                    position,
                    Some(Position::Row(_) | Position::RowCollected(..))
                ) && paths.row_sources.contains_key(cell)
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
                    let step_pos = match position {
                        Some(pos @ (Position::Collected(_) | Position::RowCollected(..))) => {
                            pos.is_collected(depth).then_some(Position::Collected(1))
                        }
                        Some(Position::Every(at)) => (depth == at).then_some(Position::Every(0)),
                        other => (depth == 0).then_some(other).flatten(),
                    };
                    incoming = incoming
                        .into_iter()
                        .flat_map(|source| source.copied_field(key, step_pos, paths))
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
        if let Self::Guarded(tests, inner) = self {
            return inner
                .copied_field(field, position, paths)
                .into_iter()
                .filter_map(|v| v.try_guarded(tests.iter().cloned()))
                .collect();
        }
        if let Self::Without(inner, removed, _) = self {
            let mut next = field.clone();
            next.removed.extend(removed.iter().cloned());
            return inner.copied_field(&next, position, paths);
        }
        if matches!(position, Some(Position::Every(_))) {
            // A copied middle value is invisible to endpoint lookups.
            // A loop must still check the original setting it came from.
            let mut rows = Sources::new();
            self.matching_rows(field, paths, &mut rows);
            return rows;
        }
        let collected = position.is_some_and(|p| p.is_collected(0));
        if collected && let Self::LocalPairs(rows) = self {
            return Self::local_pairs_omitted(rows, &field.key, &field.removed, true)
                .then_some(Self::Unknown)
                .into_iter()
                .collect();
        }
        if let Self::Member(name, _, _, side) = self {
            if (name.key != Key::Any && field.removed.contains(&name.key))
                || *side == Side::Each
                || (collected && *side == Side::First)
            {
                return Sources::new();
            }
            if collected {
                return self
                    .clone()
                    .on_side(Side::Both)
                    .project(field.key.clone(), paths)
                    .into_iter()
                    .collect();
            }
        }
        if collected
            && let Self::Cell(
                index,
                prior @ (None
                | Some(
                    Position::Collected(_) | Position::Row(_) | Position::RowCollected(..),
                )),
                prefix,
                site,
            ) = self
        {
            // Map.new consumes the last duplicate in each possible order.
            if prior.is_none()
                && let Some(keys) = prefix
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
                            rows.extend(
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
            let Some(bit) = Position::collected_bit(prefix.len()) else {
                return Sources::from([Self::Unknown]);
            };
            let next_pos = match prior {
                Some(Position::Row(row)) => Position::RowCollected(*row, bit),
                Some(Position::RowCollected(row, bits)) => Position::RowCollected(*row, bits | bit),
                Some(Position::Collected(bits)) => Position::Collected(bits | bit),
                _ => Position::Collected(bit),
            };
            return Self::Cell(*index, Some(next_pos), prefix.clone(), *site)
                .project_without(field.key.clone(), field.removed.clone(), paths)
                .into_iter()
                .collect();
        }
        self.project_without(field.key.clone(), field.removed.clone(), paths)
            .into_iter()
            .collect()
    }
}
