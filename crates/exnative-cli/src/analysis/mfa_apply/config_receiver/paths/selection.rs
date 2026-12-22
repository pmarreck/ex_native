//! Resolve keyword positions and duplicate ranks within each possible order.
#[cfg(feature = "independent")]
use super::atom_lists;
use super::{Path, Paths};

impl Paths {
    // A keyword lookup selects the first matching entry. Collectors
    // carry the position of the specific pair they consumed.
    pub(in super::super) fn position(&self, index: usize, path: Path) -> Option<usize> {
        path.position.or_else(|| {
            let first = self.keys(path).first()?;
            let keys = self.ordered_keys(index)?;
            if path.is_collected(0) {
                keys.iter().rposition(|key| key == first)
            } else {
                keys.iter().position(|key| key == first)
            }
        })
    }

    // A merged list can contain earlier, unrelated keys. Count only
    // other occurrences of this field, starting at the winning write.
    pub(in super::super) fn duplicate(&self, index: usize, path: Path) -> Option<usize> {
        // A conditional store can leave the original pairs visible.
        // Written witnesses have ids beyond the startup order.
        #[cfg(feature = "independent")]
        let keys = match self.initial_lists.get(&index) {
            Some(atom_lists::Initial::Pairs(names)) => names.as_slice(),
            _ => self.ordered_keys(index)?,
        };
        #[cfg(not(feature = "independent"))]
        let keys = self.ordered_keys(index)?;
        let row = self.position(index, path)?;
        let key = keys.get(row)?;
        let rank = keys[row + 1..].iter().filter(|k| *k == key).count();
        (rank > 0 || keys[..row].contains(key)).then_some(rank)
    }

    pub(in super::super) fn orders(
        &self,
        cell: usize,
        prefix: &[String],
    ) -> Option<Vec<&[String]>> {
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

    pub(in super::super) fn selected_rows(
        &self,
        cell: usize,
        path: Path,
        key: &str,
    ) -> Vec<(Option<bool>, usize)> {
        if let [prefix @ .., _] = self.keys(path)
            && !prefix.is_empty()
        {
            if let Some(orders) = self.nested.get(&cell).and_then(|group| group.get(prefix)) {
                return orders.selected(key, path.position, path.is_collected(prefix.len()));
            }
            // A nested map has no keyword order of its own. Its fields
            // retain the ordinal of the enclosing keyword pair.
            return self
                .duplicate(cell, path)
                .map(|rank| (None, rank))
                .into_iter()
                .collect();
        }
        #[cfg(feature = "independent")]
        if path.position.is_none()
            && let Some(rank) = self.startup_ranks.get(&cell).and_then(|r| r.get(key))
        {
            return vec![(None, if path.is_collected(0) { 0 } else { *rank })];
        }
        if let Some(variants) = self.optional.get(&cell) {
            return variants.selected(key, path.position, path.is_collected(0));
        }
        self.duplicate(cell, path)
            .map(|rank| (None, rank))
            .into_iter()
            .collect()
    }
}
