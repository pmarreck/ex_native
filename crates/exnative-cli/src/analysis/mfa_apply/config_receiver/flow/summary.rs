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
    // Only trace_case introduces a receiver. Without such an operand
    // no caller can inherit a receiver from another function, even in a
    // recursive cycle. Write summaries serve other proofs as well.
    #[cfg(feature = "independent")]
    let reads = writer.is_none();
    #[cfg(not(feature = "independent"))]
    let reads = true;
    if reads
        && !functions.values().any(|function| {
            let mut dispatch = false;
            function.body.walk(&mut |expr| {
                dispatch |= matches!(
                    &expr.kind,
                    super::ExprKind::Case {
                        module_subject: Some(_),
                        ..
                    }
                );
            });
            dispatch
        })
    {
        return BTreeMap::new();
    }
    #[cfg(feature = "independent")]
    let indexed = writer.is_some() && functions.keys().any(super::indexed::selector);
    let mut known = BTreeMap::new();
    #[cfg(feature = "independent")]
    let mut inboxes = BTreeMap::<FunctionId, super::delivery::Inbox>::new();
    // Add facts monotonically. Each function has finitely many parameter
    // positions and environment cells, including in a recursive cycle.
    // Record dependencies even before a callee has a summary. Revisit
    // only readers of newly discovered facts, including callback users.
    use std::collections::BTreeSet;
    #[cfg(feature = "independent")]
    let mut events = super::server::Events::new();
    #[cfg(feature = "independent")]
    let mut event_readers = BTreeMap::<super::server::Route, BTreeSet<&FunctionId>>::new();
    #[cfg(feature = "independent")]
    let mut registered = BTreeMap::<String, Sources>::new();
    #[cfg(feature = "independent")]
    let mut readers = BTreeMap::<String, BTreeSet<&FunctionId>>::new();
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
                tuple_sites: writer.map(|p| &p.tuple_sites),
                #[cfg(feature = "independent")]
                writes: writer
                    .filter(|p| p.runtime_loader.as_ref() != Some(&id.module))
                    .map(|_| Default::default()),
                #[cfg(feature = "independent")]
                lists: BTreeMap::new(),
                #[cfg(feature = "independent")]
                endpoints: BTreeMap::new(),
                #[cfg(feature = "independent")]
                fallbacks: Default::default(),
                #[cfg(feature = "independent")]
                cons: Default::default(),
                #[cfg(feature = "independent")]
                list_atoms: indexed.then(BTreeMap::new),
                #[cfg(feature = "independent")]
                item: Default::default(),
                #[cfg(feature = "independent")]
                for_source: Default::default(),
                shapes,
                pattern_slots: BTreeMap::new(),
                #[cfg(feature = "independent")]
                sent: Default::default(),
                #[cfg(feature = "independent")]
                callback: None,
                #[cfg(feature = "independent")]
                replacement: None,
                #[cfg(feature = "independent")]
                protected: Default::default(),
                #[cfg(feature = "independent")]
                inbox: inboxes.get(id),
                #[cfg(feature = "independent")]
                registered: &registered,
                #[cfg(feature = "independent")]
                name_reads: BTreeSet::new(),
                #[cfg(feature = "independent")]
                events: &events,
                #[cfg(feature = "independent")]
                event_reads: BTreeSet::new(),
                #[cfg(feature = "independent")]
                prefixes: BTreeMap::new(),
                literals: BTreeMap::new(),
                entries: BTreeMap::new(),
                #[cfg(feature = "independent")]
                map_fields: BTreeMap::new(),
                #[cfg(feature = "independent")]
                key_aliases: BTreeMap::new(),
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
            let fallbacks = trace.fallbacks;
            #[cfg(feature = "independent")]
            let (writes, lists, cons, endpoints, mut sent, transfers) = (
                trace.writes,
                trace.lists,
                trace.cons,
                trace.endpoints,
                trace.sent,
                trace.protected.escaping,
            );
            #[cfg(feature = "independent")]
            for tag in trace.name_reads {
                readers.entry(tag).or_default().insert(id);
            }
            #[cfg(feature = "independent")]
            for event in trace.event_reads {
                event_readers.entry(event).or_default().insert(id);
            }
            // Only publish resolved messages. A parameter number
            // from the sender has no meaning inside the receiving
            // function. Calls propagate symbolic sends to their root.
            #[cfg(feature = "independent")]
            if function.params.is_empty() {
                super::server::route_messages(&mut sent);
                for (key, sources) in &sent.events {
                    if !matches!(key.0, super::delivery::Recipient::Server(_)) {
                        continue;
                    }
                    let values = events.entry(key.clone()).or_default();
                    let before = values.len();
                    values.extend(sources.iter().cloned());
                    if before != values.len()
                        && let Some(users) = event_readers.get(key)
                    {
                        pending.extend(users.difference(&remaining).copied());
                    }
                }
                // Registrations are visible across calls. Publish concrete
                // destinations only, and revisit each name's readers when
                // another possible pid becomes known.
                for (tag, sources) in &sent.registered {
                    let pids = registered.entry(tag.clone()).or_default();
                    let before = pids.len();
                    pids.extend(
                        sources
                            .iter()
                            .filter(|s| matches!(s, Source::Spawned(_) | Source::Server(_)))
                            .cloned(),
                    );
                    if pids.len() != before
                        && let Some(users) = readers.get(tag)
                    {
                        pending.extend(users.difference(&remaining).copied());
                    }
                }
                for ((recipient, tag), sources) in &sent.messages {
                    let super::delivery::Recipient::Function(target) = recipient else {
                        continue;
                    };
                    let Some((callee, _)) = functions.get_key_value(target) else {
                        continue;
                    };
                    let inbox = inboxes
                        .entry(target.clone())
                        .or_default()
                        .entry(tag.clone())
                        .or_default();
                    let before = inbox.len();
                    inbox.extend(sources.iter().cloned());
                    if before != inbox.len() && !remaining.contains(callee) {
                        pending.insert(callee);
                    }
                }
            }
            let summary = known.entry(id.clone()).or_default();
            #[cfg(feature = "independent")]
            {
                changed |= summary.sent.merge(sent);
                for (kind, origins) in transfers {
                    let escaping = summary.escaping.entry(kind).or_default();
                    let before = escaping.len();
                    escaping.extend(origins);
                    changed |= escaping.len() != before;
                }
            }
            #[cfg(feature = "independent")]
            if let Some(writes) = writes {
                summary.lists.extend(lists);
                // Prefixes describe the latest complete visit. A wider input
                // can invalidate an earlier choice.
                summary.cons = cons;
                summary.endpoints.extend(endpoints);
                summary.fallbacks.extend(fallbacks);
                let previous = summary.writes.len();
                summary.writes.extend(writes);
                changed |= previous != summary.writes.len();
            }
            let size = summary.returned.len() + summary.receivers.len();
            #[cfg(feature = "independent")]
            Source::extend_pairs(&mut summary.returned, returned, paths.max_list);
            #[cfg(not(feature = "independent"))]
            summary.returned.extend(returned);
            for (origin, span) in receivers {
                summary.receivers.entry(origin).or_insert(span);
            }
            changed |= size != summary.returned.len() + summary.receivers.len();
            if changed && let Some(users) = callers.get(id) {
                // A recursive list walk can discover just one more tail
                // per visit. Finish its own read summary before visiting
                // every caller again. The other readers stay queued and
                // any later change in a dependency still wakes this one.
                if reads && users.contains(id) {
                    remaining.insert(id);
                }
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
