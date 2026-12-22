//! Compute the order once for each possible list. Keep physical row ids
//! even for identical atoms. Enum.uniq retains the first occurrence
//! encountered in logical order, which may be the last physical row.
use super::super::super::paths::RowSource;
use super::{Ordinal, Paths, Pick, Source, Sources, Step, View};
use std::collections::{BTreeMap, BTreeSet};

impl Source {
    pub(in super::super::super) fn sorted(roots: Sources, paths: &Paths) -> Sources {
        Self::view(roots, View::cut(false, Step::Sort), paths)
    }

    pub(in super::super::super) fn unique(roots: Sources, paths: &Paths) -> Sources {
        Self::view(roots, View::cut(false, Step::Unique), paths)
    }
}

struct Item<'a> {
    ordinal: Ordinal,
    row: usize,
    atom: Option<&'a str>,
}

impl View {
    pub(super) fn has_order(&self) -> bool {
        self.cuts
            .iter()
            .any(|(_, step)| matches!(step, Step::Sort | Step::Unique))
    }

    pub(super) fn ordered_rows(
        &self,
        paths: &Paths,
        cell: usize,
        len: usize,
        read: Option<usize>,
        pick: Pick,
    ) -> Option<BTreeSet<usize>> {
        if !self.has_order() && !matches!(pick, Pick::Minimum | Pick::Maximum) {
            return None;
        }
        let mut groups = BTreeMap::new();
        let mut selected = BTreeSet::new();
        for row in 0..len {
            if !paths.selects_row(cell, row, &Self::default(), Pick::All, read) {
                continue;
            }
            let Some(ordinal) = paths.row_ordinal(cell, row) else {
                selected.insert(row);
                continue;
            };
            let source = paths
                .row_sources
                .get(&cell)
                .and_then(|s| s.rows.get(&row))
                .copied()
                .unwrap_or(RowSource::Startup);
            let atom = match paths.row_atoms(cell, row) {
                Some([name]) => Some(name.as_str()),
                _ => None,
            };
            groups
                .entry((source, ordinal.len))
                .or_insert_with(Vec::new)
                .push(Item { ordinal, row, atom });
        }
        for ((_, size), mut items) in groups {
            items.sort_unstable_by_key(|item| item.ordinal.index);
            // Multiple layouts may reach the same store. Never invent
            // one list out of conflicting or incomplete alternatives.
            if items.len() != size
                || items
                    .iter()
                    .enumerate()
                    .any(|(i, item)| i != item.ordinal.index)
            {
                selected.extend(
                    items
                        .iter()
                        .filter(|item| self.position(item.ordinal).is_some())
                        .map(|item| item.row),
                );
            } else {
                self.select_batch(&mut items, pick, &mut selected);
            }
        }
        Some(selected)
    }

    fn select_batch(&self, items: &mut Vec<Item<'_>>, pick: Pick, selected: &mut BTreeSet<usize>) {
        for (i, &(back, step)) in self.cuts.iter().enumerate() {
            if back {
                items.reverse();
            }
            match step {
                Step::Take(n) => items.truncate(n),
                Step::Drop(n) => {
                    items.drain(..n.min(items.len()));
                }
                Step::Sort | Step::Unique if items.iter().any(|item| item.atom.is_none()) => {
                    // Even an unknown duplicate cannot change the first
                    // retained item. Later ranks can depend on that value.
                    let head = !self.arbitrary
                        && step == Step::Unique
                        && i + 1 == self.cuts.len()
                        && matches!(
                            (self.reversed != back, pick),
                            (false, Pick::First) | (true, Pick::FromEnd(1))
                        );
                    if head {
                        items.truncate(1);
                    }
                    selected.extend(items.iter().map(|item| item.row));
                    return;
                }
                Step::Sort => items.sort_by_key(|item| item.atom),
                Step::Unique => {
                    let mut seen = BTreeSet::new();
                    items.retain(|item| seen.insert(item.atom));
                }
            }
            if back {
                items.reverse();
            }
        }
        if self.reversed {
            items.reverse();
        }
        // The reducer replaces its choice on a strict comparison. Keep the first equal
        // occurrence, even for a maximum after the input was reversed.
        if !self.arbitrary
            && matches!(pick, Pick::Minimum | Pick::Maximum)
            && items.iter().all(|item| item.atom.is_some())
        {
            let selected_row = if pick == Pick::Minimum {
                items.iter().min_by_key(|item| item.atom)
            } else {
                items.iter().min_by_key(|item| std::cmp::Reverse(item.atom))
            };
            if let Some(row) = selected_row {
                selected.insert(row.row);
            }
            return;
        }
        for (index, item) in items.iter().enumerate() {
            if self.arbitrary || pick.includes(Ordinal::new(index, items.len()), &Self::default()) {
                selected.insert(item.row);
            }
        }
    }
}

#[cfg(test)]
#[test]
fn selected_atoms_match_stable_list_operations() {
    let names = ["z", "Elixir.Handler", "a", "Elixir.Handler", "a"];
    let mut paths = Paths::default();
    paths.max_list = names.len();
    let operations = [
        View::cut(false, Step::Sort),
        View::cut(false, Step::Unique),
        View {
            reversed: true,
            ..View::default()
        },
        View::cut(false, Step::Take(3)),
        View::cut(true, Step::Take(2)),
        View::cut(false, Step::Drop(1)),
    ];
    for code in 0..operations.len().pow(5) {
        let mut digits = code;
        let mut expected: Vec<_> = (0..names.len()).collect();
        let mut view = View::default();
        for _ in 0..5 {
            let op = digits % operations.len();
            digits /= operations.len();
            match op {
                0 => expected.sort_by_key(|&row| names[row]),
                1 => {
                    let mut seen = BTreeSet::new();
                    expected.retain(|&row| seen.insert(names[row]));
                }
                2 => expected.reverse(),
                3 => expected.truncate(3),
                4 => {
                    expected.drain(..expected.len().saturating_sub(2));
                }
                5 => {
                    expected.drain(..expected.len().min(1));
                }
                _ => unreachable!(),
            }
            view = view.then(&operations[op], &paths);
        }
        for distance in 1..=expected.len() + 1 {
            let mut items = names
                .iter()
                .enumerate()
                .map(|(row, &name)| Item {
                    row,
                    atom: Some(name),
                    ordinal: Ordinal::new(row, names.len()),
                })
                .collect();
            let mut actual = BTreeSet::new();
            view.select_batch(&mut items, Pick::FromEnd(distance), &mut actual);
            assert_eq!(
                actual,
                expected
                    .iter()
                    .rev()
                    .nth(distance - 1)
                    .copied()
                    .into_iter()
                    .collect(),
                "steps {code}, distance {distance}"
            );
        }
    }
}

#[cfg(test)]
#[test]
fn extrema_keep_the_first_equal_atom_in_the_current_order() {
    let names = ["z", "a", "a", "z"];
    for (reversed, low, high) in [(false, 1, 0), (true, 2, 3)] {
        let view = View {
            reversed,
            ..View::default()
        };
        for (pick, expected) in [(Pick::Minimum, low), (Pick::Maximum, high)] {
            let mut items = names
                .iter()
                .enumerate()
                .map(|(row, &name)| Item {
                    row,
                    atom: Some(name),
                    ordinal: Ordinal::new(row, names.len()),
                })
                .collect();
            let mut selected = BTreeSet::new();
            view.select_batch(&mut items, pick, &mut selected);
            assert_eq!(selected, BTreeSet::from([expected]));
        }
    }
}
