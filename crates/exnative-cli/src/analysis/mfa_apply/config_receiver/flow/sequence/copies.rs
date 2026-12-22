//! A whole-map copy observes the fields needed at its destination.
//! Follow the destination before the source for chains of copies.
use super::{BTreeMap, BTreeSet, List, Selection, Site, Usage};

pub(super) fn destination_first(
    mut cells: BTreeSet<usize>,
    lists: &BTreeMap<(usize, Site), &List>,
    defaults: &Fallbacks<'_>,
) -> Vec<usize> {
    let mut dependencies = BTreeMap::<usize, BTreeSet<usize>>::new();
    let mut users = BTreeMap::<usize, BTreeSet<usize>>::new();
    let maps = lists
        .iter()
        .filter_map(|(&(target, _), list)| Some((target, list.map_source?)));
    let backups = defaults
        .iter()
        .flat_map(|(&source, reads)| reads.iter().map(move |&(target, _)| (target, source)));
    for (target, source) in maps.chain(backups) {
        if source != target && cells.contains(&source) && cells.contains(&target) {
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

// get_env(app, key, fetch_env!(app, backup)) evaluates the backup
// eagerly. Its value reaches dispatch only if the outer read can miss.
// Index by the backup setting so we visit each edge once during the pass.
pub(super) type Fallbacks<'a> = BTreeMap<usize, BTreeSet<(usize, &'a super::Source)>>;

impl Usage {
    pub(super) fn fallback_reads<'a>(
        &'a self,
        index: &'a Fallbacks<'a>,
        cell: usize,
        unused: &'a BTreeSet<usize>,
    ) -> impl Iterator<Item = &'a super::Source> {
        index
            .get(&cell)
            .into_iter()
            .flatten()
            .filter_map(|&(target, source)| {
                // A setting used only as data cannot make a receiver
                // out of its backup. In a cycle an unvisited target has
                // neither proof, so conservatively retain that read.
                if unused.contains(&target) {
                    return None;
                }
                (!self.atom_stores.contains_key(&target)
                    || self
                        .atom_copies
                        .get(&target)
                        .is_some_and(|set| set.contains(source)))
                .then_some(source)
            })
    }

    pub(in super::super) fn copy_fields(
        &self,
        target: usize,
        store: Site,
        source: usize,
    ) -> Option<BTreeSet<Selection>> {
        if source == target || self.lists.get(&(target, store))?.map_source != Some(source) {
            return None;
        }
        let demand = self.demand.get(&(target, store))?;
        (!demand.unknown).then(|| demand.fields.iter().map(|(key, _)| key.clone()).collect())
    }
}
