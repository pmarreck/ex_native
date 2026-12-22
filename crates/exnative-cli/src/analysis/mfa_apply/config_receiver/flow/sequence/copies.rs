//! A whole-map copy observes the fields needed at its destination.
//! Follow the destination before the source for chains of copies.
use super::{BTreeMap, BTreeSet, List, Selection, Site, Usage};

pub(super) fn destination_first(
    mut cells: BTreeSet<usize>,
    lists: &BTreeMap<(usize, Site), &List>,
) -> Vec<usize> {
    let mut dependencies = BTreeMap::<usize, BTreeSet<usize>>::new();
    let mut users = BTreeMap::<usize, BTreeSet<usize>>::new();
    for (&(target, _), list) in lists {
        if let Some(source) = list.map_source
            && source != target
            && cells.contains(&source)
        {
            dependencies.entry(source).or_default().insert(target);
            users.entry(target).or_default().insert(source);
        }
    }
    let mut ready: BTreeSet<_> = cells
        .iter()
        .copied()
        .filter(|c| !dependencies.contains_key(c))
        .collect();
    let mut order = Vec::new();
    while let Some(cell) = ready.pop_first() {
        cells.remove(&cell);
        order.push(cell);
        for source in users.remove(&cell).into_iter().flatten() {
            if let Some(deps) = dependencies.get_mut(&source) {
                deps.remove(&cell);
                if deps.is_empty() {
                    ready.insert(source);
                }
            }
        }
    }
    // A cycle has no first member. A destination without a proof
    // still demands the whole map, so this order remains conservative.
    order.extend(cells);
    order
}

impl Usage {
    pub(in super::super) fn copy_fields(
        &self,
        target: usize,
        store: Site,
        source: usize,
    ) -> Option<&BTreeSet<Selection>> {
        if source == target || self.lists.get(&(target, store))?.map_source != Some(source) {
            return None;
        }
        let demand = self.demand.get(&(target, store))?;
        (!demand.unknown).then_some(&demand.fields)
    }
}
