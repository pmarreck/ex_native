//! Propagate receiver selections through saved snapshots.
use super::super::{Selection, Side};
use super::{BTreeMap, BTreeSet, Demand, FunctionId, Program, Proof, Site, Usage};
// First assume every forwarded snapshot is observable. If a later
// replacement makes a store irrelevant, drop only that store's demand
// on its input. Independent reads keep their original demands.
pub(super) fn trace_reads(
    program: &Program,
    cell: usize,
    mut reads: BTreeMap<Site, Demand>,
    forwarded: Vec<(Site, Site, Selection)>,
    restores: &BTreeSet<(Site, Site)>,
    escaped: &BTreeSet<FunctionId>,
) -> Option<Usage> {
    let prove = |mut reads: BTreeMap<Site, Demand>| {
        if restores.is_empty() {
            return Proof::run(program, cell, reads, escaped);
        }
        // Transfer the actual selectors of each restore to its getter.
        // Keep the getter's identity, so a later read cannot see writes
        // between capture and restore. Each pass adds only selectors
        // already present in this function or a finite getter identity.
        loop {
            let proof = Proof::run(program, cell, reads.clone(), escaped)?;
            let mut changed = false;
            for &(getter, store) in restores {
                let mut selected = proof.demand.get(&(cell, store))?.clone();
                if selected == Demand::default() {
                    continue;
                }
                selected.snapshots = BTreeSet::from([getter.addr()]);
                let demand = reads.get_mut(&getter)?;
                let before = demand.clone();
                demand.add(selected);
                changed |= *demand != before;
            }
            if !changed {
                return Some(proof);
            }
        }
    };
    if forwarded.is_empty() {
        return prove(reads);
    }
    let mut all = reads.clone();
    for (input, _, fields) in &forwarded {
        let d = all.get_mut(input)?;
        d.first = true;
        d.fields.insert((fields.clone(), Side::First));
    }
    let proof = prove(all)?;
    let mut changed = false;
    for (input, store, fields) in forwarded {
        if proof.demand.get(&(cell, store)) == Some(&Demand::default()) {
            changed = true;
        } else {
            let d = reads.get_mut(&input)?;
            d.first = true;
            d.fields.insert((fields, Side::First));
        }
    }
    if changed { prove(reads) } else { Some(proof) }
}
