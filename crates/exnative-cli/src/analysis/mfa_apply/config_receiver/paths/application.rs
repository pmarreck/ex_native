//! Join ordinary application writes with startup choices. Each written
//! value contributes only to the fields it can actually replace.
use super::{EnvCell, LastValue, Leaf, Paths};
pub(in super::super) struct StartupAtoms(Vec<Leaf>);

impl Paths {
    // Save only scalar startup choices. They already include required and
    // optional runtime.exs writes, and preserve unbounded choices.
    pub(in super::super) fn startup_atoms(&self, cells: &[EnvCell]) -> StartupAtoms {
        StartupAtoms(
            self.leaves
                .iter()
                .filter(|leaf| {
                    leaf.position.is_none()
                        && leaf.keys.is_empty()
                        && (cells[leaf.cell].written_by_application
                            || (cells[leaf.cell].initial.is_none()
                                && !self.boot_set.contains(&leaf.cell)))
                })
                .cloned()
                .collect(),
        )
    }

    pub(in super::super) fn restore_atoms(
        &mut self,
        original: StartupAtoms,
        visible: &std::collections::BTreeSet<usize>,
    ) {
        for leaf in original.0 {
            if visible.contains(&leaf.cell) {
                self.replaced.remove(&(leaf.cell, Vec::new()));
                self.leaves.push(leaf);
            }
        }
    }

    // Application writes can run conditionally after startup. Keep the
    // startup choices and join each written field only with the same path.
    pub(in super::super) fn with_application_writes(
        mut self,
        cells: &[EnvCell],
        shapes: &crate::shapes::Shapes,
        startup: &mut std::collections::BTreeMap<usize, Vec<String>>,
    ) -> Self {
        for (cell, entry) in cells.iter().enumerate() {
            if !entry.application_writes.is_empty() {
                if let Some(order) = self.ordered.remove(&cell)
                    && !self.optional.contains_key(&cell)
                {
                    self.remember_endpoints(cell, &order);
                    startup.insert(cell, order);
                }
                self.optional.remove(&cell);
                self.nested.remove(&cell);
            }
            for (key, layout) in &entry.application_writes {
                if let Some(key) = key {
                    // Only atom keys can overwrite a named configuration field.
                    let Some(&atom) = shapes
                        .alternatives(&key.ty())
                        .iter()
                        .find(|ty| ty.is_atom())
                    else {
                        continue;
                    };
                    let names = shapes.exact_atoms(atom).cloned().unwrap_or_else(|| {
                        self.leaves
                            .iter()
                            .filter(|leaf| leaf.cell == cell)
                            .filter_map(|leaf| leaf.keys.first().cloned())
                            .collect()
                    });
                    for name in names {
                        self.written_value(cell, vec![name], layout.ty(), shapes, &mut Vec::new());
                    }
                    continue;
                }
                self.list_layout(
                    cell,
                    layout.ty(),
                    shapes,
                    startup.get(&cell).map(Vec::as_slice),
                );
                self.written_value(cell, Vec::new(), layout.ty(), shapes, &mut Vec::new());
            }
        }
        self
    }

    // An application assignment removes the common order, but a
    // conditional write can leave the startup list in place. Preserve
    // the collector's last value separately from the first keyword hit.
    fn remember_endpoints(&mut self, cell: usize, order: &[String]) {
        let mut counts = std::collections::BTreeMap::new();
        for (row, key) in order.iter().enumerate() {
            let (count, last) = counts.entry(key).or_insert((0usize, row));
            *count += 1;
            *last = row;
        }
        counts.retain(|_, (count, _)| *count > 1);
        if counts.is_empty() {
            return;
        }
        // Scan the leaves once, even when many keys have duplicates.
        for leaf in &self.leaves {
            if leaf.cell == cell
                && !leaf.non_atom
                && let [key] = leaf.keys.as_slice()
                && let Some(&(count, last)) = counts.get(key)
                && leaf.position == Some(last)
            {
                self.startup_ranks
                    .entry(cell)
                    .or_default()
                    .insert(key.clone(), count - 1);
                self.collected.entry(cell).or_default().insert(
                    leaf.keys.clone(),
                    LastValue {
                        atoms: leaf.atoms.clone(),
                        application_unknown: leaf.application_unknown,
                    },
                );
            }
        }
    }

    pub(in super::super) fn restore_order(&mut self, cell: usize, order: Vec<String>) {
        if matches!(
            self.initial_lists.get(&cell),
            Some(super::atom_lists::Initial::Pairs(_))
        ) {
            self.initial_lists.remove(&cell);
        }
        self.ordered.insert(cell, order);
    }

    pub(in super::super) fn has_field(&self, cell: usize, names: &[String]) -> bool {
        self.leaves
            .iter()
            .any(|leaf| leaf.cell == cell && leaf.keys == names)
    }

    pub(in super::super) fn application_fields(
        &self,
    ) -> std::collections::BTreeSet<(usize, Vec<String>)> {
        self.leaves
            .iter()
            .map(|leaf| (leaf.cell, leaf.keys.clone()))
            .collect()
    }

    pub(in super::super) fn written_value(
        &mut self,
        cell: usize,
        keys: Vec<String>,
        value: crate::analysis::Type,
        shapes: &crate::shapes::Shapes,
        active: &mut Vec<crate::shapes::TypeKey>,
    ) {
        self.contribute(cell, keys, value, shapes, active, true)
    }

    // A first-only contribution must leave the map result untouched,
    // including when a map field contains another map.
    pub(in super::super) fn write_first(
        &mut self,
        cell: usize,
        keys: Vec<String>,
        value: crate::analysis::Type,
        shapes: &crate::shapes::Shapes,
        active: &mut Vec<crate::shapes::TypeKey>,
    ) {
        self.contribute(cell, keys, value, shapes, active, false)
    }

    fn contribute(
        &mut self,
        cell: usize,
        keys: Vec<String>,
        value: crate::analysis::Type,
        shapes: &crate::shapes::Shapes,
        active: &mut Vec<crate::shapes::TypeKey>,
        include_last: bool,
    ) {
        if include_last
            && self
                .collected
                .get(&cell)
                .is_some_and(|map| map.contains_key(&keys))
        {
            self.collect_last(cell, &keys, value, shapes);
        }
        for &member in shapes.alternatives(&value) {
            if let Some(crate::shapes::Shape::Map(_, Some(fields))) = shapes.get(member) {
                if active.contains(&member.canonical_key()) {
                    continue;
                }
                active.push(member.canonical_key());
                for (key, &inner) in fields {
                    let mut nested = keys.clone();
                    nested.push(key.clone());
                    self.contribute(cell, nested, inner, shapes, active, include_last);
                }
                active.pop();
            }
            // Only atom-valued leaves can be module names.
            if !member.is_atom() {
                continue;
            }
            let names = shapes.exact_atoms(member);
            let separate = self.written_lists.contains_key(&cell) && keys.len() > 1;
            if let Some(leaf) = self.leaves.iter_mut().find(|leaf| {
                leaf.cell == cell && leaf.keys == keys && (!separate || leaf.position.is_none())
            }) {
                if let Some(names) = names {
                    if leaf.non_atom || !leaf.atoms.is_empty() {
                        leaf.atoms.extend(names.iter().cloned());
                    }
                } else {
                    leaf.atoms.clear();
                    leaf.application_unknown = true;
                }
                leaf.non_atom = false;
            } else {
                self.leaves.push(Leaf {
                    position: None,
                    application_unknown: names.is_none(),
                    non_atom: false,
                    cell,
                    keys: keys.clone(),
                    atoms: names.into_iter().flatten().cloned().collect(),
                });
            }
        }
    }
}

impl Paths {
    pub(in super::super) fn collect_last(
        &mut self,
        cell: usize,
        names: &[String],
        value: crate::analysis::Type,
        shapes: &crate::shapes::Shapes,
    ) {
        use std::collections::btree_map::Entry;
        let entry = self
            .collected
            .entry(cell)
            .or_default()
            .entry(names.to_vec());
        // Once the last occurrence is tracked separately, the first
        // occurrence no longer describes what Map.new can return.
        let (last, mut unknown) = match entry {
            Entry::Occupied(entry) => {
                let last = entry.into_mut();
                let unknown = last.atoms.is_empty();
                (last, unknown)
            }
            Entry::Vacant(entry) => {
                let initial = self
                    .leaves
                    .iter()
                    .find(|l| l.cell == cell && l.keys == names);
                let unknown = initial.is_some_and(|leaf| !leaf.non_atom && leaf.atoms.is_empty());
                let last = entry.insert(LastValue {
                    atoms: initial.map_or_else(Vec::new, |leaf| leaf.atoms.clone()),
                    application_unknown: initial.is_some_and(|leaf| leaf.application_unknown),
                });
                (last, unknown)
            }
        };
        for &member in shapes.alternatives(&value) {
            if member.is_atom() {
                if let Some(exact) = shapes.exact_atoms(member) {
                    last.atoms.extend(exact.iter().cloned());
                } else {
                    last.application_unknown = true;
                    unknown = true;
                }
            }
        }
        if unknown {
            last.atoms.clear();
        }
    }
}

impl Paths {
    // The initial application-write join precedes the backwards pass.
    // Undo both the type and origin contributions of unreachable stores.
    pub(in super::super) fn restore_fields(
        &mut self,
        startup: Self,
        fields: &std::collections::BTreeSet<(usize, Vec<String>)>,
    ) {
        let mut originals = std::collections::BTreeMap::new();
        for leaf in startup.leaves {
            let key = (leaf.cell, leaf.keys.clone());
            if fields.contains(&key) {
                self.origins.remove(&key);
                originals.insert(key, leaf);
            }
        }
        for current in &mut self.leaves {
            if let Some(original) = originals.remove(&(current.cell, current.keys.clone())) {
                *current = original;
            }
        }
    }

    pub(in super::super) fn replace_defaults(
        &mut self,
        fields: std::collections::BTreeSet<(usize, Vec<String>)>,
    ) {
        if fields.is_empty() {
            return;
        }
        self.leaves
            .retain(|leaf| !fields.contains(&(leaf.cell, leaf.keys.clone())));
        for (cell, names) in &fields {
            if let [key] = names.as_slice() {
                if let Some(ranks) = self.startup_ranks.get_mut(cell) {
                    ranks.remove(key);
                }
                if let Some(values) = self.collected.get_mut(cell) {
                    values.remove(names);
                }
            }
        }
        self.replaced.extend(fields);
    }
}
