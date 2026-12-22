//! A bound key keeps the same value throughout a map expression, even
//! when that value has no finite set of known atoms. Only keep the last
//! occurrence of the same binding. Distinct variables can still alias.
use super::{BTreeMap, ExprKind, Sources, Trace, TypedExpr, insert};
use std::collections::BTreeSet;

#[derive(Clone)]
pub(super) struct Entry {
    version: Option<u32>,
    keys: Sources,
    values: Sources,
    value_type: crate::analysis::Type,
}

impl Entry {
    pub(super) fn new(
        key: &TypedExpr,
        value: &TypedExpr,
        keys: &Sources,
        values: &Sources,
        aliases: &BTreeMap<u32, u32>,
    ) -> Self {
        Self {
            version: match key.kind {
                ExprKind::Variable(v) => Some(*aliases.get(&v).unwrap_or(&v)),
                _ => None,
            },
            keys: keys.clone(),
            value_type: value.ty,
            // A numeric insertion still wins a key collision. An
            // is_atom guard may then select the lookup fallback.
            values: if value.ty.is_integer() || value.ty.is_float() {
                Sources::from([super::Source::Stored(value.ty.canonical_key(), None)])
            } else {
                values.clone()
            },
        }
    }
}

// Keep one node per update. Reconstruct a map only when a write needs
// it. Repeated merges can share an entire earlier map.
pub(super) type Maps = BTreeMap<*const TypedExpr, Entry>;

impl<'a> Trace<'a, '_> {
    pub(super) fn bound_map(
        &self,
        map: &'a TypedExpr,
        sources: &mut Sources,
    ) -> Option<super::sequence::List> {
        let mut pending = vec![map];
        let mut visited = BTreeSet::new();
        let mut entries = Vec::new();
        while let Some(expr) = pending.pop() {
            let expr = self.literal(expr).unwrap_or(expr);
            let site = std::ptr::from_ref(expr);
            if !visited.insert(site) {
                continue;
            }
            match &expr.kind {
                ExprKind::Map(items) => {
                    let values = self.entries.get(&site)?;
                    if values.len() != items.len() {
                        return None;
                    }
                    entries.extend(items.iter().zip(values).rev().map(
                        |((key, value), (keys, fields))| {
                            Entry::new(key, value, keys, fields, &self.key_aliases)
                        },
                    ));
                }
                ExprKind::MapPut { map, .. } => {
                    entries.push(self.map_fields.get(&site)?.clone());
                    pending.push(map);
                }
                ExprKind::Maps {
                    operation: super::MapsOperation::Merge,
                    operands,
                    ..
                } => {
                    pending.push(&operands[0]);
                    pending.push(&operands[1]);
                }
                _ => return None,
            }
        }
        // The traversal is newest first. Only repeated bindings are
        // guaranteed to collide. All expressions have run in source order.
        let mut seen = BTreeSet::new();
        let before = entries.len();
        entries.retain(|entry| entry.version.is_none_or(|v| seen.insert(v)));
        if seen.is_empty() {
            return None;
        }
        entries.reverse();
        if entries.len() != before {
            *sources = entries.iter().fold(Sources::new(), |roots, entry| {
                insert(
                    roots,
                    &entry.keys,
                    entry.values.clone(),
                    map.ty.canonical_key(),
                )
            });
        }
        let bindings = entries
            .into_iter()
            .map(|entry| {
                if entry.keys.len() != 1
                    || !matches!(
                        entry.keys.first()?,
                        super::Source::Stored(_, None) | super::Source::Unknown
                    )
                {
                    return None;
                }
                // A binary or tuple occupies the key even when it has no
                // atom source of its own. Keep the field's original sources
                // above for projections into the tuple. Only the top-level
                // lookup uses this marker to order conflicting bindings.
                let ty = entry.value_type;
                if ty.is_bit_sequence()
                    || matches!(self.shapes.get(ty), Some(crate::shapes::Shape::Tuple(_)))
                {
                    return Some((
                        entry.version?,
                        Sources::from([super::Source::Stored(ty.canonical_key(), None)]),
                    ));
                }
                if entry.values.is_empty()
                    || !entry
                        .values
                        .iter()
                        .all(|v| matches!(v, super::Source::Stored(..)))
                {
                    return None;
                }
                Some((entry.version?, entry.values))
            })
            .collect::<Option<Vec<_>>>()?;
        Some(super::sequence::List::bound_map(bindings))
    }
}
