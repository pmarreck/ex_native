//! A projection can only be a subsequence of keys that actually occurs
//! in a configured value. Represent it as a slice of a known path. This
//! bounds recursive summaries without choosing an arbitrary depth limit.
#[cfg(feature = "independent")]
mod application;
#[cfg(feature = "independent")]
mod atom_lists;
#[cfg(feature = "independent")]
mod nested;
mod optional;
use crate::analysis::{EnvCell, EnvKey, ExprKind, TypedExpr};

#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Path {
    leaf: usize,
    pub(super) position: Option<usize>,
    pub(super) collected: bool,
    start: usize,
    end: usize,
    // A suffix outside the finite projection vocabulary can only
    // select an unknown value. Remember that fact through local calls.
    pub(super) further: bool,
}

struct Leaf {
    position: Option<usize>,
    cell: usize,
    keys: Vec<String>,
    // A non-atom field masks an earlier computed key. An empty
    // atom set otherwise means a runtime choice without a finite set.
    non_atom: bool,
    atoms: Vec<String>,
    application_unknown: bool,
}

// None means that any projection can observe this copy.
#[cfg(feature = "independent")]
type CopySource = (
    super::sources::Source,
    Option<std::collections::BTreeSet<super::sources::Selection>>,
);

#[derive(Default)]
pub(super) struct Paths {
    #[cfg(feature = "independent")]
    pub(super) max_list: usize,
    #[cfg(feature = "independent")]
    pub(super) replaced: std::collections::BTreeSet<(usize, Vec<String>)>,
    #[cfg(feature = "independent")]
    pub(super) origins: std::collections::BTreeMap<
        (usize, Vec<String>),
        std::collections::BTreeSet<crate::analysis::app_env::WrittenAtom>,
    >,
    #[cfg(feature = "independent")]
    pub(super) copies: std::collections::BTreeMap<usize, std::collections::BTreeSet<CopySource>>,
    collected:
        std::collections::BTreeMap<usize, std::collections::BTreeMap<Vec<String>, Vec<String>>>,
    leaves: Vec<Leaf>,
    // Only literal keys in an unmodified setting establish presence.
    // A map layout can survive deletion and is insufficient here.
    #[cfg(feature = "independent")]
    pub(super) required: std::collections::BTreeMap<usize, std::collections::BTreeSet<String>>,
    #[cfg(feature = "independent")]
    atom_lists: std::collections::BTreeMap<usize, Vec<String>>,
    #[cfg(feature = "independent")]
    written_lists: std::collections::BTreeMap<usize, Vec<atom_lists::Row>>,
    optional: std::collections::BTreeMap<usize, optional::Orders>,
    nested: std::collections::BTreeMap<
        usize,
        std::collections::BTreeMap<Vec<String>, optional::Orders>,
    >,
    // A complete, unmodified keyword setting has a known iteration
    // order. This includes entries that contain no atom-valued leaves.
    ordered: std::collections::BTreeMap<usize, Vec<String>>,
}

impl Paths {
    pub fn from_cells(cells: &[EnvCell]) -> Self {
        let mut paths = Self::default();
        for (index, cell) in cells.iter().enumerate() {
            if matches!(cell.name, EnvKey::Application(..))
                && let Some(value) = &cell.initial
            {
                paths.collect(index, &mut Vec::new(), value, None);
                #[cfg(feature = "independent")]
                if !cell.written_by_application
                    && let ExprKind::Map(entries) = &value.kind
                {
                    for (key, _) in entries {
                        if let ExprKind::Atom(name) = &key.kind {
                            paths
                                .required
                                .entry(index)
                                .or_default()
                                .insert(name.clone());
                        }
                    }
                }
            }
        }
        paths
    }

    #[cfg(feature = "independent")]
    pub(super) fn hydrate<'a>(
        mut self,
        cells: &[EnvCell],
        boot: impl Iterator<Item = &'a crate::direct::BootWrite>,
    ) -> Self {
        use crate::direct::BootValue;
        let boot: Vec<_> = boot.collect();
        self.optional_orders(cells, &boot);
        let mut group = None;
        let mut fields = std::collections::BTreeSet::new();
        for write in boot {
            let [app, key, keys @ ..] = write.path.as_slice() else {
                continue;
            };
            let Some(cell) = cells.iter().position(
                |cell| matches!(&cell.name, EnvKey::Application(a, k) if a == app && k == key),
            ) else {
                continue;
            };
            self.required.remove(&cell);
            // Each keyword assignment is recorded parent first. Remove
            // the old field only on its first occurrence in this call.
            // Later duplicates belong to the same incoming list.
            if keys.is_empty() {
                self.atom_lists.remove(&cell);
                fields.clear();
                group =
                    (!write.optional && matches!(write.value, BootValue::Keyword)).then_some(cell);
                if group.is_some() && cells[cell].initial.is_none() {
                    self.ordered.entry(cell).or_default();
                }
            }
            let duplicate = group == Some(cell) && keys.len() == 1 && !fields.insert(&keys[0]);
            // A required keyword merge removes the old entries of the
            // written key, then appends the new one. Preserve the order
            // of all unrelated keys, including duplicate fields.
            let position = match keys {
                [] if matches!(write.value, BootValue::Keyword) => None,
                [name] if !write.optional && !matches!(write.value, BootValue::Keyword) => {
                    self.ordered.get_mut(&cell).map(|order| {
                        if !duplicate && order.contains(name) {
                            let mut offset = 0usize;
                            let shifted: Vec<_> = order
                                .iter()
                                .enumerate()
                                .map(|(index, key)| {
                                    let new = index - offset;
                                    offset += usize::from(key == name);
                                    new
                                })
                                .collect();
                            for leaf in &mut self.leaves {
                                if leaf.cell == cell
                                    && let Some(row) = leaf.position
                                {
                                    leaf.position = Some(shifted[row]);
                                }
                            }
                            order.retain(|key| key != name);
                        }
                        order.push(name.clone());
                        order.len() - 1
                    })
                }
                _ => {
                    self.ordered.remove(&cell);
                    None
                }
            };
            if write.optional {
                match &write.value {
                    BootValue::Keyword => continue,
                    BootValue::Choices(names) | BootValue::Partial { atoms: names, .. } => {
                        if let Some(leaf) = self
                            .leaves
                            .iter_mut()
                            .find(|leaf| leaf.cell == cell && leaf.keys == keys)
                        {
                            if leaf.non_atom || !leaf.atoms.is_empty() {
                                leaf.non_atom = false;
                                leaf.atoms
                                    .extend(names.iter().map(|(name, _)| name.clone()));
                            }
                            continue;
                        }
                        if self.leaves.iter().any(|leaf| {
                            leaf.cell == cell
                                && keys.starts_with(&leaf.keys)
                                && leaf.atoms.is_empty()
                        }) {
                            continue;
                        }
                    }
                    BootValue::Dynamic
                    | BootValue::OpenMap
                    | BootValue::Map
                    | BootValue::NonAtom => (),
                }
            }
            self.leaves.retain_mut(|leaf| {
                if leaf.cell != cell
                    || duplicate
                    || (write.optional && matches!(write.value, BootValue::Choices(_)))
                    || !write.replaces(&leaf.keys, keys)
                {
                    return true;
                }
                if matches!(write.value, BootValue::Dynamic | BootValue::OpenMap)
                    && leaf.keys.len() > keys.len()
                {
                    // Retain the path for diagnostics but never the old names.
                    leaf.atoms.clear();
                    leaf.non_atom = false;
                    return true;
                }
                matches!(write.value, BootValue::Keyword) && leaf.atoms.is_empty()
            });
            let atoms = match &write.value {
                BootValue::Partial { atoms, .. } if atoms.is_empty() => continue,
                BootValue::Choices(values) | BootValue::Partial { atoms: values, .. } => {
                    values.iter().map(|(atom, _)| atom.clone()).collect()
                }
                BootValue::Dynamic | BootValue::OpenMap => Vec::new(),
                BootValue::Map | BootValue::NonAtom if write.optional => Vec::new(),
                BootValue::NonAtom
                    if self.leaves.iter().any(|leaf| {
                        leaf.cell == cell && leaf.atoms.is_empty() && keys.starts_with(&leaf.keys)
                    }) =>
                {
                    Vec::new()
                }
                BootValue::Keyword | BootValue::Map | BootValue::NonAtom => continue,
            };
            self.leaves.push(Leaf {
                position,
                application_unknown: false,
                non_atom: !write.optional && matches!(write.value, BootValue::NonAtom),
                cell,
                keys: keys.to_vec(),
                atoms,
            });
        }
        self
    }

    fn collect(
        &mut self,
        cell: usize,
        keys: &mut Vec<String>,
        value: &TypedExpr,
        position: Option<usize>,
    ) {
        match &value.kind {
            ExprKind::Atom(atom) => self.leaves.push(Leaf {
                position,
                application_unknown: false,
                non_atom: false,
                cell,
                keys: keys.clone(),
                atoms: vec![atom.clone()],
            }),
            ExprKind::List { items, tail: None } => {
                #[cfg(feature = "independent")]
                {
                    self.max_list = self.max_list.max(items.len());
                }
                #[cfg(feature = "independent")]
                if keys.is_empty()
                    && !items.is_empty()
                    && let Some(atoms) = items
                        .iter()
                        .map(|item| match &item.kind {
                            ExprKind::Atom(name) => Some(name.clone()),
                            _ => None,
                        })
                        .collect::<Option<Vec<_>>>()
                {
                    self.atom_lists.insert(cell, atoms);
                    return;
                }
                // Retain order only for complete keyword settings. An
                // entry still occupies its slot if it holds no atoms.
                let mut order = Vec::new();
                for (row, pair) in items.iter().enumerate() {
                    if let ExprKind::Tuple(fields) = &pair.kind
                        && let [key, v] = fields.as_slice()
                        && let ExprKind::Atom(name) = &key.kind
                    {
                        let mut slot = position;
                        if keys.is_empty() {
                            order.push(name.clone());
                            slot = Some(row);
                        }
                        keys.push(name.clone());
                        self.collect(cell, keys, v, slot);
                        keys.pop();
                    }
                }
                if keys.is_empty() && order.len() == items.len() {
                    self.ordered.insert(cell, order);
                }
            }
            ExprKind::Map(entries) => {
                for (key, v) in entries {
                    if let ExprKind::Atom(name) = &key.kind {
                        keys.push(name.clone());
                        self.collect(cell, keys, v, position);
                        keys.pop();
                    }
                }
            }
            _ => (),
        }
    }

    pub(super) fn ordered_keys(&self, cell: usize) -> Option<&[String]> {
        self.ordered.get(&cell).map(Vec::as_slice)
    }

    pub fn keys(&self, path: Path) -> &[String] {
        if path.start == path.end {
            return &[];
        }
        &self.leaves[path.leaf].keys[path.start..path.end]
    }

    pub(super) fn unbounded_source(&self, index: usize, path: Path) -> &'static str {
        let keys = self.keys(path);
        #[cfg(feature = "independent")]
        if keys.is_empty() && path.position.is_some() && self.written_lists.contains_key(&index) {
            return "An application write";
        }
        let last_unknown = path.collected
            && !path.further
            && self
                .collected
                .get(&index)
                .and_then(|fields| fields.get(keys))
                .is_some_and(Vec::is_empty);
        if last_unknown
            || self.leaves.iter().any(|leaf| {
                leaf.cell == index && leaf.application_unknown && keys.starts_with(&leaf.keys)
            })
        {
            "An application write"
        } else {
            "config/runtime.exs"
        }
    }

    // A keyword lookup selects the first matching entry. Collectors
    // carry the position of the specific pair they consumed.
    pub(super) fn position(&self, index: usize, path: Path) -> Option<usize> {
        path.position.or_else(|| {
            let first = self.keys(path).first()?;
            self.ordered_keys(index)?
                .iter()
                .position(|key| key == first)
        })
    }

    // A merged list can contain earlier, unrelated keys. Count only
    // other occurrences of this field, starting at the winning write.
    pub(super) fn duplicate(&self, index: usize, path: Path) -> Option<usize> {
        let keys = self.ordered_keys(index)?;
        let row = self.position(index, path)?;
        let key = keys.get(row)?;
        let rank = keys[row + 1..].iter().filter(|k| *k == key).count();
        (rank > 0 || keys[..row].contains(key)).then_some(rank)
    }

    pub(super) fn orders(&self, cell: usize, prefix: &[String]) -> Option<Vec<&[String]>> {
        if !prefix.is_empty() {
            return Some(
                self.nested
                    .get(&cell)?
                    .get(prefix)?
                    .keys
                    .iter()
                    .map(Vec::as_slice)
                    .collect(),
            );
        }
        if let Some(variants) = self.optional.get(&cell) {
            return Some(variants.keys.iter().map(Vec::as_slice).collect());
        }
        Some(vec![self.ordered_keys(cell)?])
    }

    pub(super) fn selected_rows(
        &self,
        cell: usize,
        path: Path,
        key: &str,
    ) -> Vec<(Option<bool>, usize)> {
        if let [prefix @ .., _] = self.keys(path)
            && !prefix.is_empty()
        {
            return self
                .nested
                .get(&cell)
                .and_then(|group| group.get(prefix))
                .map(|orders| orders.selected(key, path.position))
                .unwrap_or_default();
        }
        if let Some(variants) = self.optional.get(&cell) {
            return variants.selected(key, path.position);
        }
        self.duplicate(cell, path)
            .map(|rank| (None, rank))
            .into_iter()
            .collect()
    }

    pub fn atoms(&self, index: usize, path: Path) -> Option<&[String]> {
        #[cfg(feature = "independent")]
        if let Some(row) = path.position
            && self.keys(path).is_empty()
            && self.list_len(index).is_some()
        {
            return self.row_atoms(index, row);
        }
        if path.collected
            && !path.further
            && let Some(names) = self
                .collected
                .get(&index)
                .and_then(|fields| fields.get(self.keys(path)))
        {
            return Some(names);
        }
        let keys = self.keys(path);
        if !path.further
            && let [prefix @ .., key] = keys
            && let Some(orders) = self.nested.get(&index).and_then(|group| group.get(prefix))
        {
            return orders.atoms(key, path.position);
        }
        if !path.further
            && let [key] = keys
            && let Some(variants) = self.optional.get(&index)
        {
            return variants.atoms(key, path.position);
        }
        let position = self.position(index, path);
        let closest = self
            .leaves
            .iter()
            .filter(|leaf| {
                leaf.cell == index
                    && keys.starts_with(&leaf.keys)
                    && (position.is_none() || position == leaf.position)
            })
            .max_by_key(|leaf| (leaf.keys.len(), std::cmp::Reverse(leaf.position)))?;
        if closest.non_atom {
            return None;
        }
        if closest.atoms.is_empty() || (!path.further && closest.keys == keys) {
            Some(&closest.atoms)
        } else {
            None
        }
    }

    pub fn append(&self, prefix: Path, suffix: &[String]) -> Option<Path> {
        if prefix.further || suffix.is_empty() {
            return Some(prefix);
        }
        let keys = self.keys(prefix);
        let length = keys.len() + suffix.len();
        self.leaves
            .iter()
            .enumerate()
            .find_map(|(leaf, entry)| {
                let start = entry
                    .keys
                    .windows(length)
                    .position(|slice| slice.starts_with(keys) && slice.ends_with(suffix))?;
                Some(Path {
                    leaf,
                    start,
                    end: start + length,
                    further: false,
                    position: prefix.position,
                    collected: prefix.collected,
                })
            })
            .or_else(|| {
                self.leaves
                    .iter()
                    .any(|leaf| leaf.atoms.is_empty())
                    .then_some(Path {
                        further: true,
                        ..prefix
                    })
            })
    }
}

impl Paths {
    pub(super) fn depth(&self) -> usize {
        self.leaves
            .iter()
            .map(|leaf| leaf.keys.len())
            .max()
            .unwrap_or(0)
    }

    // An unrestricted key can select every child of this particular
    // container. Include the unknown remainder of a computed container.
    pub(super) fn children(
        &self,
        cell: usize,
        prefix: Path,
        out: &mut std::collections::BTreeSet<Path>,
    ) {
        let keys = self.keys(prefix);
        for (leaf, entry) in self.leaves.iter().enumerate() {
            if entry.cell == cell
                && !prefix.further
                && entry.keys.starts_with(keys)
                && entry.keys.len() > keys.len()
            {
                out.insert(Path {
                    leaf,
                    start: 0,
                    end: keys.len() + 1,
                    further: false,
                    position: prefix.position,
                    collected: prefix.collected,
                });
            }
        }
        if self.atoms(cell, prefix).is_some_and(<[String]>::is_empty) {
            out.insert(Path {
                further: true,
                ..prefix
            });
        }
    }
}
