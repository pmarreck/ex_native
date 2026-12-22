//! Project a position relative to the current list view. A recursive
//! walker may revisit a helper after consuming more of the same list.
//! Once past every known list, further offsets describe the same
//! unknown suffix, so the summary vocabulary stays finite.
mod order;
use super::{Paths, Position, Source, Sources, iteration::Items};
use crate::analysis::ListEnd;

impl Source {
    // Materialize a fixed slice only when its positions can be mapped
    // independently. Sorting and deduplication require a complete batch.
    pub(in super::super) fn append_slice(&self, paths: &Paths) -> Option<Sources> {
        let Self::Window(view, root) = self else {
            return None;
        };
        if view.arbitrary || view.has_order() {
            return None;
        }
        let Self::Cell(cell, None, keys, site) = root.as_ref() else {
            return None;
        };
        if !keys.is_empty() {
            return None;
        }
        let len = paths.fixed_length(*cell)?;
        let mut rows = Sources::new();
        for row in 0..len {
            paths.row_atoms(*cell, row)?;
            if let Some(pos) = view.position(Ordinal::new(row, len)) {
                let item = Self::Cell(*cell, Some(Position::Row(row)), Vec::new(), *site);
                rows.insert(Self::Values(Some(pos), Box::new(item)));
            }
        }
        if rows.is_empty() {
            rows.insert(Self::ListLength(0));
        }
        Some(rows)
    }

    // Either end gives a lower bound on length, even if we cannot
    // identify which element is at the requested index.
    pub(in super::super) fn guarantees_item(&self, paths: &Paths, offset: u64) -> bool {
        if let Some(len) = self.fixed_list_len(paths) {
            return offset < len as u64;
        }
        matches!(self,Self::Cell(cell,None,keys,Some(site))
            if keys.is_empty() && usize::try_from(offset).is_ok_and(|index|
                paths.leading_item(*cell,site.addr(),index).is_some()
                || paths.trailing_item(*cell,site.addr(),index).is_some()))
    }

    // A delete can expose the getter's own default without adding
    // any stored rows. Do not use the startup length in that case.
    #[cfg(feature = "independent")]
    pub(in super::super) fn proven_empty(&self, paths: &Paths) -> bool {
        let root = match self {
            Self::Window(_, inner) => inner.as_ref(),
            _ => self,
        };
        !matches!(root, Self::Cell(cell, ..) if paths.changed_settings.contains(cell))
            && self.fixed_list_len(paths) == Some(0)
    }

    // Length proofs can discard an eager default's value, never its
    // effects. Reverse and sort preserve length. An arbitrary slice
    // or duplicate removal can shorten the list by an unknown amount.
    pub(in super::super) fn fixed_list_len(&self, paths: &Paths) -> Option<usize> {
        match self {
            Self::ListLength(len) => Some(*len),
            Self::LocalPairs(rows) => Some(rows.len()),
            Self::Values(Some(row), _) => Some(row.len),
            Self::Cell(cell, None, keys, _) if keys.is_empty() => paths.fixed_length(*cell),
            Self::Window(view, root) if !view.arbitrary => {
                let mut length = root.fixed_list_len(paths)?;
                // Composed views cap offsets at the largest configured
                // list. A longer literal can lose cuts at that boundary.
                if length > paths.max_list.max(1) {
                    return None;
                }
                for &(_, step) in &view.cuts {
                    if step == Step::Unique {
                        // Reuse the entire ordered view, including cuts before
                        // and after deduplication. A fixed cell has exactly
                        // one startup layout and no reaching replacements.
                        let Self::Cell(cell, ..) = root.as_ref() else {
                            return None;
                        };
                        let size = paths.fixed_length(*cell)?;
                        if !(0..size).all(|row| matches!(paths.row_atoms(*cell, row), Some([_]))) {
                            return None;
                        }
                        return Some(
                            view.ordered_rows(paths, *cell, size, None, Pick::All)?
                                .len(),
                        );
                    }
                    length = step.remaining(length);
                }
                Some(length)
            }
            _ => None,
        }
    }

    pub(in super::super) fn list_projection(
        roots: &Sources,
        end: Option<ListEnd>,
        paths: &Paths,
    ) -> Sources {
        Self::project_item(roots, 0, end, paths)
    }

    pub(in super::super) fn project_item(
        roots: &Sources,
        skip: usize,
        end: Option<ListEnd>,
        paths: &Paths,
    ) -> Sources {
        let mut values = Self::selected_items(roots, View::skip(skip), end.into(), paths);
        // An untracked element can still supply an atom to a writer.
        if values.is_empty() {
            values.insert(Self::Unknown);
        }
        values
    }

    pub(in super::super) fn selected_items(
        roots: &Sources,
        view: View,
        pick: Pick,
        paths: &Paths,
    ) -> Sources {
        let mut items = Sources::new();
        for root in roots {
            match root {
                Self::Cell(index, None, path, site) if path.is_empty() => {
                    // The item selected from a keyword list is the pair,
                    // not just the value. Preserve both its physical row
                    // and its key so a nested map projection can continue.
                    // Each alternative order starts at its own first item.
                    let add_pair = |items: &mut Sources, row, name: &String| {
                        let cell = Self::Cell(
                            *index,
                            Some(Position::Row(row)),
                            vec![super::Selection::named(name.clone())],
                            *site,
                        );
                        items.extend(super::pair(0, Sources::from([Self::Literal(name.clone())])));
                        items.extend(super::pair(1, Sources::from([cell])));
                    };
                    // Preserve the read even if the layout names no key.
                    // The reaching writes provide exact rows after arguments
                    // have been substituted into the helper's summary.
                    if paths.pending_pairs.contains(index) {
                        let key = super::Selection {
                            key: super::Key::Any,
                            removed: Default::default(),
                        };
                        let value = Self::Cell(*index, Some(Position::Every(0)), vec![key], *site);
                        items.extend(super::pair(1, Sources::from([value])));
                    }
                    if let Some(orders) = paths.orders(*index, &[]) {
                        let mut offset = 0;
                        for order in orders {
                            for (i, name) in order.iter().enumerate() {
                                if !pick.includes(Ordinal::new(i, order.len()), &view) {
                                    continue;
                                }
                                add_pair(&mut items, offset + i, name);
                            }
                            offset += order.len();
                        }
                    }
                    if let Some(len) = paths.list_len(*index) {
                        let read = site.map(|p| p.addr());
                        if let Some(id) = read
                            && let Some((back, offset)) = pick.endpoint(&view, paths)
                            && let Some(values) = if back {
                                paths.trailing_item(*index, id, offset)
                            } else {
                                paths.leading_item(*index, id, offset)
                            }
                        {
                            items.extend(values.iter().cloned());
                            continue;
                        }
                        let ordered = view.ordered_rows(paths, *index, len, read, pick);
                        for row in 0..len {
                            if ordered.as_ref().map_or_else(
                                || paths.selects_row(*index, row, &view, pick, read),
                                |selected| selected.contains(&row),
                            ) {
                                use super::super::paths::PairKey;
                                if let Some(source) = paths
                                    .row_sources
                                    .get(index)
                                    .and_then(|rows| rows.forwarded.get(&row))
                                {
                                    items.insert(source.clone());
                                    continue;
                                }
                                let cell =
                                    Self::Cell(*index, Some(Position::Row(row)), Vec::new(), *site);
                                match paths.pair_key(*index, row) {
                                    Some(PairKey::Named(name)) => add_pair(&mut items, row, &name),
                                    Some(PairKey::Computed) => {
                                        items
                                            .extend(super::pair(0, Sources::from([Self::Unknown])));
                                        items.extend(super::pair(1, Sources::from([cell])));
                                    }
                                    None => {
                                        items.insert(cell);
                                    }
                                }
                            }
                        }
                    }
                }
                Self::Window(prior, inner) => {
                    let offset = prior.then(&view, paths);
                    items.extend(Self::selected_items(
                        &Sources::from([*inner.clone()]),
                        offset,
                        pick,
                        paths,
                    ));
                }
                Self::LocalPairs(rows) => {
                    for (i, row) in rows.iter().enumerate() {
                        if pick.includes(Ordinal::new(i, rows.len()), &view) {
                            items.extend(row.fields.iter().cloned());
                        }
                    }
                }
                // A generator over a list of lists consumes one layer.
                // The batch joins all inner lists, so it cannot identify
                // a particular outer position or a remaining suffix.
                Self::Batch(_, inner) if view.complete() && pick == Pick::All => {
                    items.insert(*inner.clone());
                }
                Self::Values(Some(row), inner) => {
                    if pick.includes(*row, &view) {
                        items.insert(*inner.clone());
                    }
                }
                Self::Values(None, inner) => {
                    // Defer the ordinal until the caller supplies the
                    // keyword and its list of alternative key orders.
                    items.extend(inner.selected(&view, pick, paths));
                }
                Self::Parameter(index, path) => {
                    items.insert(Self::ItemParameter(
                        *index,
                        path.clone(),
                        Items::Values(view.clone(), pick),
                        None,
                    ));
                }
                _ => (),
            }
        }
        items
    }

    pub(in super::super) fn tail(roots: Sources, count: usize, paths: &Paths) -> Sources {
        Self::view(roots, View::skip(paths.offset(0, count)), paths)
    }

    pub(in super::super) fn reverse(roots: Sources, paths: &Paths) -> Sources {
        Self::view(
            roots,
            View {
                reversed: true,
                ..View::default()
            },
            paths,
        )
    }

    pub(super) fn view(roots: Sources, view: View, paths: &Paths) -> Sources {
        if view == View::default() {
            return roots;
        }
        roots
            .into_iter()
            .filter_map(|root| match root {
                Self::Window(prior, inner) => {
                    let combined = prior.then(&view, paths);
                    Some(if combined == View::default() {
                        *inner
                    } else {
                        Self::Window(combined, inner)
                    })
                }
                Self::Without(inner, removed, true)
                    if let Some(rest) = view.without_inserted_head() =>
                {
                    let remaining = Self::Without(inner, removed, false);
                    Self::view(Sources::from([remaining]), rest, paths).pop_first()
                }
                Self::ListLength(_)
                | Self::Parameter(..)
                | Self::Values(..)
                | Self::LocalPairs(..)
                | Self::Cell(..)
                | Self::Without(..) => Some(Self::Window(view.clone(), Box::new(root))),
                Self::Guarded(tests, inner) => {
                    Self::view(Sources::from([*inner]), view.clone(), paths)
                        .pop_first()
                        .and_then(|value| value.try_guarded(tests))
                }
                _ => None,
            })
            .collect()
    }
}

// Cuts refer to physical ends, so reversing the list just changes
// which end the next operation will address.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Step {
    Drop(usize),
    Take(usize),
    Sort,
    Unique,
}

impl Step {
    fn remaining(self, len: usize) -> usize {
        match self {
            Self::Drop(n) => len.saturating_sub(n),
            Self::Take(n) => len.min(n),
            Self::Sort | Self::Unique => len,
        }
    }
}

#[derive(Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(in super::super) struct View {
    cuts: Vec<(bool, Step)>,
    // A take that covers every finite layout can still hide the other
    // end of a longer runtime list. Keep that information across reversals.
    hidden: [bool; 2],
    pub(super) reversed: bool,
    // A runtime count can expose any of the rows still in view.
    pub(super) arbitrary: bool,
}

impl View {
    pub(in super::super) fn skip(front: usize) -> Self {
        Self::cut(false, Step::Drop(front))
    }

    fn cut(back: bool, cut: Step) -> Self {
        let mut result = Self::default();
        if cut != Step::Drop(0) {
            result.cuts.push((back, cut));
        }
        result
    }

    pub(super) fn complete(&self) -> bool {
        self.cuts.is_empty() && !self.arbitrary
    }

    fn without_inserted_head(&self) -> Option<Self> {
        let &(false, Step::Drop(n)) = self.cuts.first()? else {
            return None;
        };
        let mut rest = self.clone();
        if n == 1 {
            rest.cuts.remove(0);
        } else {
            rest.cuts[0].1 = Step::Drop(n - 1);
        }
        Some(rest)
    }

    // A retained take or drop strictly reduces the length bound.
    // Unique is idempotent even with intervening slices or sorts.
    // Consecutive stable sorts retain only the last direction.
    // Adjacent drops from the same end also collapse to one offset.
    // A recursive call therefore cannot keep growing the summary.
    fn then(&self, next: &Self, paths: &Paths) -> Self {
        let mut result = self.clone();
        if result.arbitrary {
            return result;
        }
        for back in [false, true] {
            result.hidden[usize::from(back ^ self.reversed)] |= next.hidden[usize::from(back)];
        }
        let mut remaining = result
            .cuts
            .iter()
            .fold(paths.max_list.max(1), |len, (_, cut)| cut.remaining(len));
        for &(from_back, cut) in &next.cuts {
            let back = from_back != self.reversed;
            if matches!(cut, Step::Sort | Step::Unique) {
                if cut == Step::Unique && result.cuts.iter().any(|&(_, kind)| kind == Step::Unique)
                {
                    continue;
                }
                if cut == Step::Sort && matches!(result.cuts.last(), Some((_, Step::Sort))) {
                    result.cuts.pop();
                }
                result.cuts.push((back, cut));
                continue;
            }
            let smaller = cut.remaining(remaining);
            if smaller == remaining {
                if matches!(cut, Step::Take(_)) {
                    result.hidden[usize::from(!back)] = true;
                } else {
                    // Finite rows have run out. Further drops on a longer
                    // list need offsets beyond the summary bound.
                    result.hidden = [true; 2];
                }
                continue;
            }
            if let Step::Drop(n) = cut
                && let Some((prior_back, Step::Drop(prior))) = result.cuts.last_mut()
                && *prior_back == back
            {
                *prior = paths.offset(*prior, n);
            } else {
                result.cuts.push((back, cut));
            }
            remaining = smaller;
        }
        result.reversed ^= next.reversed;
        result.arbitrary = next.arbitrary;
        result
    }

    pub(super) fn position(&self, row: Ordinal) -> Option<Ordinal> {
        let (mut start, mut end) = (0, row.len);
        for &(back, cut) in &self.cuts {
            if matches!(cut, Step::Sort | Step::Unique) {
                break;
            }
            let width = cut.remaining(end - start);
            if back == matches!(cut, Step::Take(_)) {
                start = end - width;
            } else {
                end = start + width;
            }
        }
        if !(start..end).contains(&row.index) {
            return None;
        }
        let index = if self.reversed {
            end - 1 - row.index
        } else {
            row.index - start
        };
        Some(Ordinal::new(index, end - start))
    }
}

impl Source {
    pub(in super::super) fn slice(
        roots: &Sources,
        take: bool,
        counts: Option<Vec<i64>>,
        paths: &Paths,
    ) -> Sources {
        let Some(counts) = counts else {
            return Self::view(
                roots.clone(),
                View {
                    arbitrary: true,
                    ..View::default()
                },
                paths,
            );
        };
        counts
            .into_iter()
            .flat_map(|n| {
                let count = usize::try_from(n.unsigned_abs()).unwrap_or(usize::MAX);
                let cut = if take {
                    Step::Take(count)
                } else {
                    Step::Drop(count)
                };
                Self::view(roots.clone(), View::cut(n < 0, cut), paths)
            })
            .collect()
    }
}

// A row belongs to a specific list alternative. Its distance from the
// end cannot be recovered from the union of all visible list lengths.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(in super::super) struct Ordinal {
    pub(in super::super) index: usize,
    pub(in super::super) len: usize,
}

impl Ordinal {
    pub(in super::super) fn new(index: usize, len: usize) -> Self {
        debug_assert!(index < len);
        Self { index, len }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(in super::super) enum Pick {
    All,
    First,
    FromEnd(usize),
    Minimum,
    Maximum,
}

impl From<Option<ListEnd>> for Pick {
    fn from(end: Option<ListEnd>) -> Self {
        match end {
            None => Self::All,
            Some(ListEnd::First) => Self::First,
            Some(ListEnd::Last) => Self::FromEnd(1),
        }
    }
}

impl Pick {
    fn endpoint(self, view: &View, paths: &Paths) -> Option<(bool, usize)> {
        if view.arbitrary {
            return None;
        }
        let (back, mut offset) = match self {
            Self::First => (view.reversed, 0usize),
            Self::FromEnd(n) => (!view.reversed, n.checked_sub(1)?),
            Self::All | Self::Minimum | Self::Maximum => return None,
        };
        if view.hidden[usize::from(back)] {
            return None;
        }
        // Walk cuts backwards to recover the index in the original list.
        // A cut at the opposite end needs an exact length.
        for &(side, step) in view.cuts.iter().rev() {
            match step {
                Step::Drop(n) if side == back => offset = offset.checked_add(n)?,
                Step::Take(n) if side == back && offset < n => {}
                _ => return None,
            }
        }
        (offset < paths.max_list.max(1)).then_some((back, offset))
    }

    pub(in super::super) fn includes(self, row: Ordinal, view: &View) -> bool {
        let Some(row) = view.position(row) else {
            return false;
        };
        if view.arbitrary || view.has_order() {
            return true;
        }
        match self {
            // Without a complete batch of atom names, any row can win.
            Self::All | Self::Minimum | Self::Maximum => true,
            Self::First => row.index == 0,
            Self::FromEnd(distance) => row.len - row.index == distance,
        }
    }
}

#[cfg(test)]
mod tests;
