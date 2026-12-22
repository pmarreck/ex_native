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
                // Every replacement occupies its key, including a list,
                // map or tuple. Nested lookups still use the original
                // fields above. Only top-level atoms enter this ordering.
                let ty = entry.value_type;
                let variants = self.shapes.alternatives(&ty);
                if variants.iter().all(|t| !t.is_atom()) {
                    return Some((
                        entry.version?,
                        Sources::from([super::Source::Stored(ty.canonical_key(), None)]),
                    ));
                }
                if variants.iter().any(|t| !t.is_atom()) {
                    // An is_atom guard can select only the atom arms.
                    // Never discard an opaque arm that might supply a
                    // module missing from the recorded alternatives.
                    let mut atoms = Sources::new();
                    let mut names = BTreeSet::new();
                    for source in entry.values {
                        match &source {
                            super::Source::Stored(layout, _) if layout.ty().is_atom() => {
                                names.extend(self.shapes.exact_atoms(layout.ty())?.iter().cloned());
                            }
                            super::Source::Cell(cell, None, keys, Some(_)) if keys.is_empty() => {
                                // A getter contributes its own receiver site.
                                // Distinct origins can share the same atom.
                                let choices = self.paths.atoms(*cell, super::Path::default())?;
                                if choices.is_empty() {
                                    return None;
                                }
                                names.extend(choices.iter().cloned());
                            }
                            super::Source::Stored(..)
                            | super::Source::Unknown
                            | super::Source::TupleField(..)
                            | super::Source::Values(..)
                            | super::Source::Member(..) => continue,
                            _ => return None,
                        }
                        atoms.insert(source);
                    }
                    for &t in variants.iter().filter(|t| t.is_atom()) {
                        if !self.shapes.exact_atoms(t)?.is_subset(&names) {
                            return None;
                        }
                    }
                    return (!atoms.is_empty()).then_some((entry.version?, atoms));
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
