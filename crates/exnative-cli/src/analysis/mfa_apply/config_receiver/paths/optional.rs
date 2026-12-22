//! An optional keyword merge can leave the build-time list intact.
//! Keep possible orders local to this cell. Combining independent
//! settings would create a product of unrelated branch choices.
use std::collections::BTreeMap;
#[cfg(feature = "independent")]
use std::collections::BTreeSet;

pub(super) struct Orders {
    pub keys: Vec<Vec<String>>,
    rows: Vec<Row>,
    first: BTreeMap<String, Vec<String>>,
    last: BTreeMap<String, Vec<String>>,
}

#[derive(Clone)]
struct Row {
    runtime: bool,
    rank: usize,
    atoms: Vec<String>,
}

impl Orders {
    pub fn atoms(&self, key: &str, row: Option<usize>, collected: bool) -> Option<&[String]> {
        let values = match row {
            Some(index) => &self.rows.get(index)?.atoms,
            None if collected => self.last.get(key)?,
            None => self.first.get(key)?,
        };
        (!values.is_empty()).then_some(values.as_slice())
    }

    pub fn selected(
        &self,
        key: &str,
        position: Option<usize>,
        collected: bool,
    ) -> Vec<(Option<bool>, usize)> {
        // A unique field already has precise source locations in active().
        if self
            .keys
            .iter()
            .all(|keys| keys.iter().filter(|name| *name == key).take(2).count() < 2)
        {
            return Vec::new();
        }
        let mut offset = 0;
        let mut selected = Vec::new();
        for keys in &self.keys {
            let found = if collected {
                keys.iter().rposition(|name| name == key)
            } else {
                keys.iter().position(|name| name == key)
            };
            if let Some(index) = found {
                let pos = position.unwrap_or(offset + index);
                if (offset..offset + keys.len()).contains(&pos) {
                    let row = &self.rows[pos];
                    selected.push((Some(row.runtime), row.rank));
                }
            }
            offset += keys.len();
        }
        selected
    }
}

#[cfg(feature = "independent")]
impl super::Paths {
    pub(super) fn optional_orders(
        &mut self,
        cells: &[super::EnvCell],
        boot: &[&crate::direct::BootWrite],
    ) {
        let mut groups = BTreeMap::new();
        for &write in boot {
            if let [app, key, ..] = write.path.as_slice() {
                groups
                    .entry((app, key))
                    .or_insert_with(Vec::new)
                    .push(write);
            }
        }
        'cells: for (cell, entry) in cells.iter().enumerate() {
            let super::EnvKey::Application(app, key) = &entry.name else {
                continue;
            };
            let writes = groups
                .get(&(app, key))
                .map(Vec::as_slice)
                .unwrap_or_default();
            self.nested_orders(cell, entry, writes);
            if !writes.iter().any(|w| w.optional) {
                continue;
            }
            let initial = match self.ordered.get(&cell) {
                Some(keys) => keys.as_slice(),
                None if entry.initial.is_none() => &[],
                None => continue,
            };
            let mut choices = vec![Vec::new(); initial.len()];
            for leaf in self.leaves.iter().filter(|leaf| leaf.cell == cell) {
                let Some(index) = leaf.position.filter(|_| leaf.keys.len() == 1) else {
                    continue 'cells;
                };
                choices[index].clone_from(&leaf.atoms);
            }
            if let Some(orders) = Orders::build(initial, choices, writes, 2) {
                self.optional.insert(cell, orders);
            }
        }
    }
}

#[cfg(feature = "independent")]
impl Orders {
    pub(super) fn build(
        initial: &[String],
        choices: Vec<Vec<String>>,
        writes: &[&crate::direct::BootWrite],
        depth: usize,
    ) -> Option<Self> {
        use crate::direct::BootValue;
        // Count positions from the end of each source independently.
        // A required assignment hides earlier calls for just the keys
        // it writes. Keep every duplicate inside the winning call.
        let calls: Vec<_> = writes
            .chunk_by(|_, next| next.path.len() != depth)
            .collect();
        let mut replaced = BTreeSet::new();
        let mut ranks = BTreeMap::new();
        let mut base = Vec::new();
        let mut optional = Vec::new();
        for (index, call) in calls.into_iter().enumerate().rev() {
            let [parent, fields @ ..] = call else {
                unreachable!()
            };
            if parent.path.len() != depth
                || !matches!(parent.value, BootValue::Keyword)
                || fields.is_empty()
            {
                return None;
            }
            let mut batch = Vec::new();
            for field in fields.iter().rev() {
                let BootValue::Choices(names) = &field.value else {
                    return None;
                };
                if field.path.len() != depth + 1 || field.optional != parent.optional {
                    return None;
                }
                let key = &field.path[depth];
                if replaced.contains(key) {
                    continue;
                }
                let rank = ranks.entry(key).or_insert(0);
                let atoms = names.iter().map(|(name, _)| name.clone()).collect();
                batch.push((
                    index + 1,
                    key,
                    Row {
                        runtime: true,
                        rank: *rank,
                        atoms,
                    },
                ));
                *rank += 1;
            }
            if parent.optional {
                if !batch.is_empty() {
                    batch.reverse();
                    optional.push(batch);
                }
            } else {
                replaced.extend(batch.iter().map(|(_, key, _)| *key));
                base.extend(batch);
            }
        }
        ranks.clear();
        for (key, atoms) in initial.iter().zip(choices).rev() {
            if !replaced.contains(key) {
                let rank = ranks.entry(key).or_insert(0);
                base.push((
                    0,
                    key,
                    Row {
                        runtime: false,
                        rank: *rank,
                        atoms,
                    },
                ));
                *rank += 1;
            }
        }
        base.reverse();

        // For any one key, its last write is either required or
        // belongs to a single optional call. Preserve the relative
        // order of all required entries without enumerating subsets.
        let mut orders = Orders {
            keys: Vec::new(),
            rows: Vec::new(),
            first: BTreeMap::new(),
            last: BTreeMap::new(),
        };
        let mut add = |entries: Vec<(usize, &String, Row)>| {
            let mut seen = BTreeSet::new();
            let mut last = BTreeMap::new();
            let mut keys = Vec::new();
            for (_, key, row) in entries {
                if seen.insert(key) {
                    orders
                        .first
                        .entry(String::clone(key))
                        .or_default()
                        .extend_from_slice(&row.atoms);
                }
                last.insert(key, orders.rows.len());
                keys.push(String::clone(key));
                orders.rows.push(row);
            }
            for (key, index) in last {
                orders
                    .last
                    .entry(String::clone(key))
                    .or_default()
                    .extend_from_slice(&orders.rows[index].atoms);
            }
            orders.keys.push(keys);
        };
        add(base.clone());
        for batch in optional.into_iter().rev() {
            let index = batch[0].0;
            let keys: BTreeSet<_> = batch.iter().map(|(_, key, _)| *key).collect();
            let split = base.partition_point(|row| row.0 < index);
            add(base[..split]
                .iter()
                .filter(|row| !keys.contains(row.1))
                .cloned()
                .chain(batch)
                .chain(base[split..].iter().cloned())
                .collect());
        }
        Some(orders)
    }
}
