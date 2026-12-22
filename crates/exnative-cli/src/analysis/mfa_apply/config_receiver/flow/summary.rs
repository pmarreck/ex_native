//! Compute finite call summaries independently for writes and reads.
#[cfg(feature = "independent")]
use super::Project;
use super::{FunctionId, LoweredFunction, Path, Paths, Source, Sources, Span, Summary, Trace};
use std::collections::BTreeMap;
pub(super) fn summaries<'a>(
    shapes: &crate::shapes::Shapes,
    functions: &'a BTreeMap<FunctionId, LoweredFunction>,
    paths: &Paths,
    #[cfg(feature = "independent")] writer: Option<&Project>,
) -> BTreeMap<FunctionId, Summary<'a>> {
    let mut known = BTreeMap::new();
    // Add facts monotonically. Each function has finitely many parameter
    // positions and environment cells, including in a recursive cycle.
    // Record dependencies even before a callee has a summary. Revisit
    // only readers of newly discovered facts, including callback users.
    use std::collections::BTreeSet;
    let mut callers: BTreeMap<FunctionId, BTreeSet<&FunctionId>> = BTreeMap::new();
    let mut pending: BTreeSet<_> = functions.keys().collect();
    while !pending.is_empty() {
        let mut remaining = std::mem::take(&mut pending);
        while let Some(id) = remaining.pop_first() {
            let function = &functions[id];
            let mut changed = false;
            let vars = function
                .params
                .iter()
                .enumerate()
                .map(|(index, (version, _))| {
                    (
                        *version,
                        Sources::from([Source::Parameter(index, Vec::new())]),
                    )
                })
                .collect();
            let mut trace = Trace {
                owner: id,
                #[cfg(feature = "independent")]
                writes: writer
                    .filter(|p| p.runtime_loader.as_ref() != Some(&id.module))
                    .map(|_| Default::default()),
                #[cfg(feature = "independent")]
                lists: BTreeMap::new(),
                #[cfg(feature = "independent")]
                item: Default::default(),
                #[cfg(feature = "independent")]
                for_source: Default::default(),
                shapes,
                map_fields: BTreeMap::new(),
                #[cfg(feature = "independent")]
                sent: BTreeMap::new(),
                #[cfg(feature = "independent")]
                prefixes: BTreeMap::new(),
                literals: BTreeMap::new(),
                entries: BTreeMap::new(),
                captures: BTreeMap::new(),
                closure_inputs: BTreeMap::new(),
                paths,
                known: &known,
                dependencies: Default::default(),
                functions,
                receivers: BTreeMap::new(),
            };
            let returned = trace.visit(&function.body, &vars, &[]);
            for dependency in trace.dependencies {
                callers.entry(dependency).or_default().insert(id);
            }
            let receivers = trace.receivers;
            #[cfg(feature = "independent")]
            let (writes, lists) = (trace.writes, trace.lists);
            let summary = known.entry(id.clone()).or_default();
            #[cfg(feature = "independent")]
            if let Some(writes) = writes {
                summary.lists.extend(lists);
                let previous = summary.writes.len();
                summary.writes.extend(writes);
                changed |= previous != summary.writes.len();
            }
            let size = summary.returned.len() + summary.receivers.len();
            summary.returned.extend(returned);
            for (origin, span) in receivers {
                summary.receivers.entry(origin).or_insert(span);
            }
            changed |= size != summary.returned.len() + summary.receivers.len();
            if changed && let Some(users) = callers.get(id) {
                pending.extend(users.difference(&remaining).copied());
            }
        }
    }
    known
}
type Selected<'a> = BTreeMap<((usize, Path), super::Site<'a>, usize, usize), &'a Span>;
pub(super) fn receivers<'a>(
    shapes: &crate::shapes::Shapes,
    functions: &'a BTreeMap<FunctionId, LoweredFunction>,
    paths: &Paths,
) -> Selected<'a> {
    summaries(
        shapes,
        functions,
        paths,
        #[cfg(feature = "independent")]
        None,
    )
    .into_values()
    .flat_map(|summary| summary.receivers)
    .flat_map(|((origin, site), span)| {
        origin
            .receivers(paths)
            .into_iter()
            .map(move |key @ (index, path)| {
                // A copied field keeps its source location, but the dispatch
                // branches were built for the setting the caller read.
                let (proof_cell, depth) = match &origin {
                    Source::Cell(target, None, keys, _)
                        if *target != index
                            && !keys.is_empty()
                            && keys.len() <= paths.keys(path).len()
                            && keys
                                .iter()
                                .rev()
                                .zip(paths.keys(path).iter().rev())
                                .all(|(key, name)| key.literal().as_ref() == Some(name)) =>
                    {
                        (*target, keys.len())
                    }
                    _ => (index, paths.keys(path).len()),
                };
                ((key, site, proof_cell, depth), span)
            })
    })
    .collect()
}
