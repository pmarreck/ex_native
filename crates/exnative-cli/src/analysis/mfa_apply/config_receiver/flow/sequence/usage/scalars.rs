//! Select atom-valued settings before joining possible callback modules.
use super::super::super::list::Choices;
use super::{BTreeMap, BTreeSet, Demand, FunctionId, Program, Site, Source, Summary, Usage};

pub(super) fn record(
    result: &mut Usage,
    cell: usize,
    program: &Program,
    proof: &Usage,
    atoms: &BTreeMap<(usize, Site), Choices>,
    summaries: &BTreeMap<FunctionId, Summary<'_>>,
    boot_set: bool,
) {
    let sites = &proof.reaching[&cell];
    let keep = proof
        .startup
        .get(&cell)
        .is_some_and(|d| *d != Demand::default());
    if sites.is_empty() && !keep {
        return;
    }
    // A saved scalar can still see the startup value even if a later
    // assignment replaces it before dispatch. A map or a list needs
    // its own field selection and ordering proof.
    let setting = &program.application_env[cell];
    if (keep || !sites.is_disjoint(&result.deletes))
        && (setting
            .application_writes
            .iter()
            .any(|(key, layout)| key.is_some() || !layout.ty().is_atom())
            || setting
                .initial
                .as_ref()
                .is_some_and(|value| !value.ty.is_atom()))
    {
        return;
    }
    let mut values = Vec::new();
    let mut origins = BTreeSet::new();
    // Without a required startup value, a getter reached before the
    // first application write can choose its default. A conditional
    // runtime.exs assignment cannot establish presence on every path.
    let mut missing = if keep && setting.initial.is_none() && !boot_set {
        proof.startup[&cell].snapshots.clone()
    } else {
        BTreeSet::new()
    };
    for &store in sites {
        if let Some(choices) = atoms.get(&(cell, store)) {
            values.extend_from_slice(choices);
        } else if result.deletes.contains(&store) {
            let reads = &proof.demand[&(cell, store)].snapshots;
            if reads.is_empty() {
                return;
            }
            missing.extend(reads.iter().copied());
        } else {
            return;
        }
    }
    // Match defaults by getter identity. A later getter after a
    // required write cannot expose its default to this read.
    if !missing.is_empty() {
        let mut inputs = BTreeSet::new();
        for (target, source, site) in summaries.values().flat_map(|s| &s.fallbacks) {
            let read = site.store.addr();
            if cell != *target || !missing.contains(&read) {
                continue;
            }
            match source {
                Source::Stored(ty, origin) => {
                    values.push(ty.ty());
                    origins.extend(origin.as_deref().cloned());
                }
                Source::Cell(..) => {
                    inputs.insert(source.clone());
                }
                _ => return,
            }
        }
        // A raising fetch has no fallback value. Its presence must not
        // erase the alternatives of a different getter of this cell.
        if !inputs.is_empty() {
            result.atom_copies.insert(cell, inputs);
        }
    }
    if keep {
        result.startup_atoms.insert(cell);
    }
    if !origins.is_empty() {
        result.atom_defaults.insert(cell, origins);
    }
    result.atom_stores.insert(cell, values);
}
