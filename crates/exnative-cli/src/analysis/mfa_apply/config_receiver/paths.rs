//! A projection can only be a subsequence of keys that actually occurs
//! in a configured value. Represent it as a slice of a known path. This
//! bounds recursive summaries without choosing an arbitrary depth limit.
use crate::analysis::{EnvCell, EnvKey, ExprKind, TypedExpr};

#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Path {
    leaf: usize,
    pub(super) position: Option<usize>,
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
    // Empty means a runtime expression without a known finite set.
    atoms: Vec<String>,
    application_unknown: bool,
}

#[derive(Default)]
pub(super) struct Paths {
    leaves: Vec<Leaf>,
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
            // Each keyword assignment is recorded parent first. Remove
            // the old field only on its first occurrence in this call.
            // Later duplicates belong to the same incoming list.
            if keys.is_empty() {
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
                    BootValue::Choices(names) => {
                        if let Some(leaf) = self
                            .leaves
                            .iter_mut()
                            .find(|leaf| leaf.cell == cell && leaf.keys == keys)
                        {
                            if !leaf.atoms.is_empty() {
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
                    BootValue::Dynamic => (),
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
                if matches!(write.value, BootValue::Dynamic) && leaf.keys.len() > keys.len() {
                    // Retain the path for diagnostics but never the old names.
                    leaf.atoms.clear();
                    return true;
                }
                matches!(write.value, BootValue::Keyword) && leaf.atoms.is_empty()
            });
            let atoms = match &write.value {
                BootValue::Choices(values) => values.iter().map(|(atom, _)| atom.clone()).collect(),
                BootValue::Dynamic => Vec::new(),
                BootValue::Keyword => continue,
            };
            self.leaves.push(Leaf {
                position,
                application_unknown: false,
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
                cell,
                keys: keys.clone(),
                atoms: vec![atom.clone()],
            }),
            ExprKind::List { items, tail: None } => {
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
        if self.leaves.iter().any(|leaf| {
            leaf.cell == index && leaf.application_unknown && keys.starts_with(&leaf.keys)
        }) {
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

    pub fn atoms(&self, index: usize, path: Path) -> Option<&[String]> {
        let keys = self.keys(path);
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

#[cfg(feature = "independent")]
impl Paths {
    // Application writes can run conditionally after startup. Keep the
    // startup choices and join each written field only with the same path.
    pub(super) fn with_application_writes(
        mut self,
        cells: &[EnvCell],
        shapes: &crate::shapes::Shapes,
    ) -> Self {
        for (cell, entry) in cells.iter().enumerate() {
            if !entry.application_writes.is_empty() {
                self.ordered.remove(&cell);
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
                self.written_value(cell, Vec::new(), layout.ty(), shapes, &mut Vec::new());
            }
        }
        self
    }

    fn written_value(
        &mut self,
        cell: usize,
        keys: Vec<String>,
        value: crate::analysis::Type,
        shapes: &crate::shapes::Shapes,
        active: &mut Vec<crate::shapes::TypeKey>,
    ) {
        for &member in shapes.alternatives(&value) {
            if let Some(crate::shapes::Shape::Map(_, Some(fields))) = shapes.get(member) {
                if active.contains(&member.canonical_key()) {
                    continue;
                }
                active.push(member.canonical_key());
                for (key, &inner) in fields {
                    let mut nested = keys.clone();
                    nested.push(key.clone());
                    self.written_value(cell, nested, inner, shapes, active);
                }
                active.pop();
            }
            // Only atom-valued leaves can be module names.
            if !member.is_atom() {
                continue;
            }
            let names = shapes.exact_atoms(member);
            if let Some(leaf) = self
                .leaves
                .iter_mut()
                .find(|leaf| leaf.cell == cell && leaf.keys == keys)
            {
                if let Some(names) = names {
                    if !leaf.atoms.is_empty() {
                        leaf.atoms.extend(names.iter().cloned());
                    }
                } else {
                    leaf.atoms.clear();
                    leaf.application_unknown = true;
                }
            } else {
                self.leaves.push(Leaf {
                    position: None,
                    application_unknown: names.is_none(),
                    cell,
                    keys: keys.clone(),
                    atoms: names.into_iter().flatten().cloned().collect(),
                });
            }
        }
    }
}
