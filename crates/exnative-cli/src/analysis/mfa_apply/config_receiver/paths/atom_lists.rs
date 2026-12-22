//! List endpoints are relative to each possible assignment. A write
//! never appends to the startup list. Keep their row numbers disjoint.
use super::super::sources::projection::{Ordinal, Pick, View};
use super::Paths;
use crate::analysis::Type;
use crate::analysis::app_env::WrittenAtom;
use crate::shapes::Shapes;

use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(in super::super) enum RowSource {
    Startup,
    Store(*const super::TypedExpr),
    Fallback(usize),
}

// A read can observe startup, several assignments, or both.
// Keep the proof per getter, independent of the selected row and field.
#[derive(Default)]
pub(in super::super) struct RowSources {
    pub(in super::super) reads: BTreeMap<usize, BTreeSet<RowSource>>,
    pub(in super::super) rows: BTreeMap<usize, RowSource>,
    pub(in super::super) forwarded: BTreeMap<usize, super::super::sources::Source>,
}

pub(super) enum Initial {
    Atoms(Vec<String>),
    Maps(usize),
    Pairs(Vec<String>),
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(in super::super) enum PairKey {
    Named(String),
    Computed,
}

pub(super) struct Row {
    pair: Option<PairKey>,
    position: Option<Ordinal>,
    atoms: Option<Vec<String>>,
    origin: Option<WrittenAtom>,
}

impl Paths {
    pub(super) fn collect_list(&mut self, cell: usize, items: &[super::TypedExpr]) -> bool {
        use super::ExprKind;
        if items.is_empty() {
            return false;
        }
        let rows = if items
            .iter()
            .all(|item| matches!(item.kind, ExprKind::Map(_)))
        {
            // An ordinal and a key path are independent selectors. Two
            // rows can have the same keys and repeat the same module.
            for (row, item) in items.iter().enumerate() {
                self.collect(cell, &mut Vec::new(), item, Some(row));
            }
            Initial::Maps(items.len())
        } else if let Some(atoms) = items
            .iter()
            .map(|item| match &item.kind {
                ExprKind::Atom(name) => Some(name.clone()),
                _ => None,
            })
            .collect::<Option<Vec<_>>>()
        {
            Initial::Atoms(atoms)
        } else {
            return false;
        };
        self.initial_lists.insert(cell, rows);
        true
    }

    pub(in super::super) fn is_map_row(&self, cell: usize, row: usize) -> bool {
        matches!(self.initial_lists.get(&cell), Some(Initial::Maps(len)) if row < *len)
    }

    // A row copied from another setting keeps that getter and its path.
    // Its physical position belongs to this list, but it has no local
    // atom occurrence or leaf of its own.
    pub(in super::super) fn forwarded_row(&mut self, cell: usize, position: Option<Ordinal>) {
        self.written_lists.entry(cell).or_default().push(Row {
            position,
            pair: None,
            atoms: None,
            origin: None,
        });
    }

    pub(in super::super) fn list_row(
        &mut self,
        cell: usize,
        (position, pair): (Option<Ordinal>, Option<PairKey>),
        keys: Vec<String>,
        ty: Type,
        origin: Option<WrittenAtom>,
        shapes: &Shapes,
    ) {
        debug_assert!(!self.leading.contains_key(&cell));
        let atoms: Vec<String> = shapes
            .exact_atoms(ty)
            .into_iter()
            .flatten()
            .cloned()
            .collect();
        // Keep a distinct witness for each reachable field. The physical
        // position is relative to the assignment, while the witness id
        // also distinguishes two writes to that same position.
        let atoms = if keys.is_empty() {
            Some(atoms)
        } else {
            let id = self.list_len(cell).unwrap_or_default();
            self.leaves.push(super::Leaf {
                cell,
                position: Some(id),
                keys,
                application_unknown: atoms.is_empty(),
                non_atom: false,
                atoms,
            });
            None
        };
        self.written_lists.entry(cell).or_default().push(Row {
            pair,
            position,
            atoms,
            origin,
        });
    }

    // The first summary pass needs a witness for cells that have
    // no initial list. Keep the element layout as a fallback when a
    // write cannot be resolved to individual list expressions.
    pub(super) fn list_layout(
        &mut self,
        cell: usize,
        ty: Type,
        shapes: &Shapes,
        startup: Option<&[String]>,
    ) {
        for &list in shapes.alternatives(&ty) {
            if let Some(Some(element)) = shapes.list_element(list) {
                for &item in shapes.alternatives(&element) {
                    if let Some(crate::shapes::Shape::Tuple(fields)) = shapes.get(item)
                        && let [key, value] = fields.as_slice()
                        && key.is_atom()
                    {
                        self.pair_layout(cell, *key, *value, shapes, startup);
                    } else {
                        let before = self.list_len(cell);
                        self.row_layout(
                            cell,
                            item,
                            shapes,
                            &mut Vec::new(),
                            &mut Vec::new(),
                            false,
                        );
                        // A map with only computed keys has no named
                        // leaf yet. Give the summary a row so a later
                        // lookup can supply the missing field name.
                        if matches!(shapes.get(item), Some(crate::shapes::Shape::Map(..)))
                            && self.list_len(cell) == before
                        {
                            self.forwarded_row(cell, None);
                        }
                    }
                }
            }
        }
    }

    fn pair_layout(
        &mut self,
        cell: usize,
        key: Type,
        value: Type,
        shapes: &Shapes,
        startup: Option<&[String]>,
    ) {
        for &map in shapes.alternatives(&value) {
            if !matches!(shapes.get(map), Some(crate::shapes::Shape::Map(..))) {
                continue;
            }
            if let Some(order) = startup {
                self.initial_lists
                    .entry(cell)
                    .or_insert_with(|| Initial::Pairs(order.to_vec()));
            }
            let Some(names) = shapes.exact_atoms(key) else {
                self.pending_pairs.insert(cell);
                continue;
            };
            for name in names {
                self.row_layout(
                    cell,
                    map,
                    shapes,
                    &mut vec![name.clone()],
                    &mut Vec::new(),
                    true,
                );
            }
        }
    }

    fn row_layout(
        &mut self,
        cell: usize,
        ty: Type,
        shapes: &Shapes,
        path: &mut Vec<String>,
        active: &mut Vec<crate::shapes::TypeKey>,
        pair: bool,
    ) {
        if ty.is_atom() {
            self.list_row(
                cell,
                (
                    None,
                    path.first().filter(|_| pair).cloned().map(PairKey::Named),
                ),
                path.clone(),
                ty,
                None,
                shapes,
            );
        } else if let Some(crate::shapes::Shape::Map(_, Some(fields))) = shapes.get(ty)
            && !active.contains(&ty.canonical_key())
        {
            active.push(ty.canonical_key());
            for (key, value) in fields {
                path.push(key.clone());
                for &item in shapes.alternatives(value) {
                    self.row_layout(cell, item, shapes, path, active, pair);
                }
                path.pop();
            }
            active.pop();
        }
    }

    // Reserve distinct witness IDs for startup pairs even when a
    // positional read can only see written rows. A prior keyword lookup
    // can still use that startup order after the setting is replaced.
    pub(in super::super) fn save_pairs(
        &mut self,
        cell: usize,
        order: Option<&[String]>,
        reads: std::collections::BTreeSet<usize>,
    ) {
        let original = self.ordered.remove(&cell);
        if let Some(order) = order.or(original.as_deref()) {
            self.initial_lists
                .entry(cell)
                .or_insert_with(|| Initial::Pairs(order.to_vec()));
            if !reads.is_empty() {
                self.saved_reads.insert(cell, reads);
            }
        }
    }

    pub(in super::super) fn saved_pair(
        &self,
        cell: usize,
        read: usize,
        path: super::Path,
    ) -> Option<usize> {
        if !self.saved_reads.get(&cell)?.contains(&read) {
            return None;
        }
        let Initial::Pairs(order) = self.initial_lists.get(&cell)? else {
            return None;
        };
        let name = self.keys(path).first()?;
        let mut rows = order.iter().enumerate().filter(|(_, k)| *k == name);
        if path.is_collected(0) {
            rows.next_back()
        } else {
            rows.next()
        }
        .map(|(row, _)| row)
    }

    pub(in super::super) fn saved_row(&self, cell: usize, row: usize) -> bool {
        self.row_sources.contains_key(&cell) && row < self.initial_len(cell)
    }

    pub(in super::super) fn replace_rows(&mut self, cell: usize, keep_startup: bool) {
        self.pending_pairs.remove(&cell);
        let startup = self.initial_len(cell);
        let saved = self.saved_reads.contains_key(&cell);
        if matches!(
            self.initial_lists.get(&cell),
            Some(Initial::Maps(_) | Initial::Pairs(_))
        ) || self
            .written_lists
            .get(&cell)
            .is_some_and(|rows| rows.iter().any(|r| r.atoms.is_none()))
        {
            self.leaves.retain(|leaf| {
                leaf.cell != cell
                    || leaf
                        .position
                        .is_none_or(|row| row < startup && (keep_startup || saved))
            });
        }
        self.written_lists.remove(&cell);
        // A conditional assignment still has exact positions. Only discard
        // the original rows if no path to a receiver can bypass the write.
        if keep_startup {
            return;
        }
        if !saved {
            self.initial_lists.remove(&cell);
        }
        self.replaced.insert((cell, Vec::new()));
    }

    pub(in super::super) fn list_len(&self, cell: usize) -> Option<usize> {
        if let Some(prefix) = self.leading.get(&cell) {
            return Some(prefix.visible);
        }
        let len = self.initial_len(cell) + self.written_lists.get(&cell).map_or(0, Vec::len);
        (len > 0).then_some(len)
    }

    pub(in super::super) fn fixed_length(&self, cell: usize) -> Option<usize> {
        if self.row_sources.contains_key(&cell)
            || self.written_lists.contains_key(&cell)
            || self.replaced.contains(&(cell, Vec::new()))
        {
            return None;
        }
        self.initial_lists.get(&cell)?;
        Some(self.initial_len(cell))
    }

    // Only atom rows can be renumbered without moving field witnesses.
    // Require a real element layout for the application writes.
    pub(in super::super) fn exclude_initial_atoms(&mut self, cell: usize) {
        if self.initial_atom_len(cell).is_some()
            && self
                .written_lists
                .get(&cell)
                .is_some_and(|rows| !rows.is_empty() && rows.iter().all(|row| row.atoms.is_some()))
        {
            self.initial_lists.remove(&cell);
            self.replaced.insert((cell, Vec::new()));
        }
    }

    pub(in super::super) fn initial_atom_len(&self, cell: usize) -> Option<usize> {
        match self.initial_lists.get(&cell)? {
            Initial::Atoms(names) => Some(names.len()),
            _ => None,
        }
    }

    fn initial_len(&self, cell: usize) -> usize {
        match self.initial_lists.get(&cell) {
            Some(Initial::Atoms(atoms)) => atoms.len(),
            Some(Initial::Maps(len)) => *len,
            Some(Initial::Pairs(names)) => names.len(),
            None => 0,
        }
    }

    fn written_row(&self, cell: usize, row: usize) -> Option<&Row> {
        self.written_lists
            .get(&cell)?
            .get(row.checked_sub(self.initial_len(cell))?)
    }

    pub(in super::super) fn pair_key(&self, cell: usize, row: usize) -> Option<PairKey> {
        if let Some(value) = self.written_row(cell, row) {
            return value.pair.clone();
        }
        match self.initial_lists.get(&cell)? {
            Initial::Pairs(names) => names.get(row).cloned().map(PairKey::Named),
            _ => None,
        }
    }

    pub(in super::super) fn row_atoms(&self, cell: usize, row: usize) -> Option<&[String]> {
        if let Some(value) = self.written_row(cell, row) {
            return value.atoms.as_deref();
        }
        match self.initial_lists.get(&cell)? {
            Initial::Atoms(atoms) => atoms.get(row..=row),
            Initial::Maps(_) | Initial::Pairs(_) => None,
        }
    }

    pub(in super::super) fn record_row(
        &self,
        cell: usize,
        row: usize,
        target: &mut super::EnvCell,
    ) {
        if let Some(value) = self.written_row(cell, row) {
            if let Some(origin) = &value.origin {
                target.written_receivers.insert(origin.clone());
            }
        } else if let Some([atom]) = self.row_atoms(cell, row) {
            target.element_receivers.insert((row, None), atom.clone());
        }
    }

    pub(in super::super) fn offset(&self, prior: usize, count: usize) -> usize {
        prior.saturating_add(count).min(self.max_list.max(1))
    }

    pub(in super::super) fn row_ordinal(&self, cell: usize, row: usize) -> Option<Ordinal> {
        if let Some(value) = self.written_row(cell, row) {
            return value.position;
        }
        Some(Ordinal::new(row, self.initial_len(cell)))
    }

    pub(in super::super) fn selects_row(
        &self,
        cell: usize,
        row: usize,
        view: &View,
        pick: Pick,
        read: Option<usize>,
    ) -> bool {
        if let Some(sources) = self.row_sources.get(&cell) {
            let source = sources
                .rows
                .get(&row)
                .copied()
                .unwrap_or(RowSource::Startup);
            let visible = match source {
                RowSource::Fallback(owner) => {
                    read == Some(owner)
                        || read
                            .and_then(|id| sources.reads.get(&id))
                            .is_some_and(|visible| visible.contains(&source))
                }
                RowSource::Startup | RowSource::Store(_) => read
                    .and_then(|id| sources.reads.get(&id))
                    .is_none_or(|observed| observed.contains(&source)),
            };
            if !visible {
                return false;
            }
        }
        if let Some(value) = self.written_row(cell, row) {
            // An unresolved list layout can supply any remaining item.
            return value.position.is_none_or(|i| pick.includes(i, view));
        }
        !(self.saved_reads.contains_key(&cell) && self.replaced.contains(&(cell, Vec::new())))
            && pick.includes(Ordinal::new(row, self.initial_len(cell)), view)
    }
}
