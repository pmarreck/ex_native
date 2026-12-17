//! A projection can only be a subsequence of keys that actually occurs
//! in a configured value. Represent it as a slice of a known path. This
//! bounds recursive summaries without choosing an arbitrary depth limit.
use crate::analysis::{EnvCell, EnvKey, ExprKind, TypedExpr};

#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Path {
    leaf: usize,
    start: usize,
    end: usize,
    // A suffix outside the finite projection vocabulary can only
    // select an unknown value. Remember that fact through local calls.
    pub(super) further: bool,
}

struct Leaf {
    cell: usize,
    keys: Vec<String>,
    // Empty means a runtime expression without a known finite set.
    atoms: Vec<String>,
}

#[derive(Default)]
pub(super) struct Paths(Vec<Leaf>);

impl Paths {
    pub fn from_cells(cells: &[EnvCell]) -> Self {
        let mut paths = Self::default();
        for (index, cell) in cells.iter().enumerate() {
            if matches!(cell.name, EnvKey::Application(..))
                && let Some(value) = &cell.initial
            {
                paths.collect(index, &mut Vec::new(), value);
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
        for write in boot {
            let [app, key, keys @ ..] = write.path.as_slice() else {
                continue;
            };
            let Some(cell) = cells.iter().position(
                |cell| matches!(&cell.name, EnvKey::Application(a, k) if a == app && k == key),
            ) else {
                continue;
            };
            self.0.retain_mut(|leaf| {
                if leaf.cell != cell || !write.replaces(&leaf.keys, keys) {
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
            self.0.push(Leaf {
                cell,
                keys: keys.to_vec(),
                atoms,
            });
        }
        self
    }

    fn collect(&mut self, cell: usize, keys: &mut Vec<String>, value: &TypedExpr) {
        let mut child = |key: &TypedExpr, v: &TypedExpr| {
            if let ExprKind::Atom(key) = &key.kind {
                keys.push(key.clone());
                self.collect(cell, keys, v);
                keys.pop();
            }
        };
        match &value.kind {
            ExprKind::Atom(atom) => self.0.push(Leaf {
                cell,
                keys: keys.clone(),
                atoms: vec![atom.clone()],
            }),
            ExprKind::List { items, tail: None } => {
                for pair in items {
                    if let ExprKind::Tuple(fields) = &pair.kind
                        && let [k, v] = fields.as_slice()
                    {
                        child(k, v)
                    }
                }
            }
            ExprKind::Map(entries) => {
                for (k, v) in entries {
                    child(k, v)
                }
            }
            _ => (),
        }
    }

    pub fn keys(&self, path: Path) -> &[String] {
        if path.start == path.end {
            return &[];
        }
        &self.0[path.leaf].keys[path.start..path.end]
    }

    pub fn atoms(&self, index: usize, path: Path) -> Option<&[String]> {
        let keys = self.keys(path);
        let closest = self
            .0
            .iter()
            .filter(|leaf| leaf.cell == index && keys.starts_with(&leaf.keys))
            .max_by_key(|leaf| leaf.keys.len())?;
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
        self.0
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
                })
            })
            .or_else(|| {
                self.0
                    .iter()
                    .any(|leaf| leaf.atoms.is_empty())
                    .then_some(Path {
                        further: true,
                        ..prefix
                    })
            })
    }
}
