//! Identify which settings need a backward pass and which reads can reach dispatch.
use super::{
    BTreeMap, BTreeSet, Demand, ExprKind, FunctionId, Position, Program, Proof, Site, Source,
    Summary, Usage, Writes,
};
pub(in super::super) fn usage(
    program: &Program,
    summaries: &BTreeMap<FunctionId, Summary<'_>>,
    writes: &Writes,
) -> Usage {
    let lists: BTreeMap<_, _> = summaries
        .values()
        .flat_map(|s| s.lists.iter().map(|(&k, v)| (k, v)))
        .collect();
    let candidates: BTreeSet<_> = writes
        .iter()
        .filter_map(|(cell, source, _)| {
            (matches!(source, Source::Member(..) | Source::Values(..))
                || matches!(source, Source::Cell(i, None, keys, _) if i != cell && keys.is_empty()))
            .then_some(*cell)
        })
        .chain(lists.keys().map(|(cell, _)| *cell))
        .collect();
    let mut result = Usage::default();
    // Only narrow the read consumed directly by an update. A local
    // snapshot passed to a put can also escape before the replacement.
    let mut inputs = BTreeSet::new();
    for f in program.functions.values() {
        // Record the single-use map bindings in this same traversal.
        // Walking the whole remaining body once per assignment would
        // make a chain of assignments quadratic.
        let mut bound = BTreeMap::new();
        f.body.walk(&mut |expr| {
            if let Some((version, input)) = bound_map_input(expr) {
                bound
                    .entry(version)
                    .and_modify(|entry| *entry = None)
                    .or_insert(Some((std::ptr::from_ref(input), 0usize, false)));
            }
            if let ExprKind::Variable(v) = expr.kind
                && let Some(Some((_, uses, _))) = bound.get_mut(&v)
            {
                *uses += 1;
            }
            if let ExprKind::Call(id, args)
            | ExprKind::TailCall {
                target: id, args, ..
            } = &expr.kind
                && let Some(callee) = program.functions.get(id)
                && matches!(
                    callee.body.kind,
                    ExprKind::EnvWrite { .. } | ExprKind::EnvironmentCall(_)
                )
            {
                let input = match args.as_slice() {
                    // A parameterized getter can retain the read site
                    // inside its body. Accept that site only when the
                    // entire return summary is one whole setting.
                    [single] => match &single.kind {
                        ExprKind::Call(id, _)
                            if program.functions.get(id).is_some_and(|f| {
                                super::super::calls::direct_getter(&f.body).is_none()
                            }) =>
                        {
                            summaries.get(id).and_then(|s| {
                                if s.returned.len() == 1
                                    && let Source::Cell(_, None, keys, site) = s.returned.first()?
                                    && keys.is_empty()
                                {
                                    *site
                                } else {
                                    None
                                }
                            })
                        }
                        _ => Some(std::ptr::from_ref(single)),
                    },
                    _ => None,
                };
                result
                    .inputs
                    .entry(std::ptr::from_ref(&callee.body))
                    .or_default()
                    .insert((std::ptr::from_ref(expr), input));
            }
            if let ExprKind::MapPut { map, .. } = &expr.kind {
                inputs.insert(std::ptr::from_ref(map.as_ref()));
                if let ExprKind::Variable(v) = map.kind
                    && let Some(Some((_, _, updated))) = bound.get_mut(&v)
                {
                    *updated = true;
                }
            }
            if let ExprKind::Call(id, args) = &expr.kind
                && let [input, _, _] = args.as_slice()
                && program
                    .functions
                    .get(id)
                    .is_some_and(|f| f.native_keyword_put)
            {
                inputs.insert(std::ptr::from_ref(input));
            }
        });
        for (input, uses, updated) in bound.into_values().flatten() {
            if updated && uses == 1 {
                inputs.insert(input);
            }
        }
    }
    for cell in candidates {
        let keywords =
            program.application_env[cell]
                .application_writes
                .iter()
                .all(|(key, layout)| {
                    key.is_none()
                        && program
                            .shapes
                            .alternatives(&layout.ty())
                            .iter()
                            .all(|ty| program.shapes.list_element(*ty).is_some())
                });
        let mut reads = BTreeMap::<Site, Demand>::new();
        let mut forwarded = Vec::new();
        let receivers = summaries
            .values()
            .flat_map(|s| s.receivers.keys().map(|(source, _)| (source, None)));
        let copies = writes.iter().filter_map(|(target, source, site)| {
            Some((
                source.copied_root()?,
                Some((*target, site.store, source.copied_fields())),
            ))
        });
        for (source, copied) in receivers.chain(copies) {
            let mut source = source;
            while let Source::Via(inner) = source {
                source = inner;
            }
            if let Source::Cell(index, position, keys, Some(site)) = source
                && *index == cell
            {
                // Symbolic helper keys contribute when a caller
                // instantiates them, just as in Source::receivers.
                if keys.iter().any(|key| key.unresolved()) {
                    continue;
                }
                let use_at = reads.entry(*site).or_default();
                if let Some(key) = keys.first() {
                    use_at.fields.insert(key.clone());
                    use_at.snapshots.insert(site.addr());
                } else if let Some((target, store, Some(fields))) = copied
                    && inputs.contains(site)
                {
                    // A single-use fetch for a put can only forward fields
                    // through that store. Keep the read itself in the map
                    // even if the entire store proves to be dead.
                    if target == cell && position.is_none() {
                        forwarded.push((*site, store, fields));
                        continue;
                    }
                    use_at.fields.insert(fields);
                } else {
                    use_at.unknown = true;
                }
                match position {
                    Some(Position::Collected) => use_at.last = true,
                    None => use_at.first = true,
                    Some(Position::Row(_) | Position::Every) => {
                        use_at.first = true;
                        use_at.last = true;
                        use_at.every = true;
                    }
                }
            }
        }
        if reads.values().any(|usage| usage.every) {
            result.iterated.insert(cell);
        }
        if !reads.is_empty()
            && let Some(proof) = trace_reads(program, cell, reads, forwarded)
        {
            if let Some(sites) = proof.reaching.get(&cell) {
                result.capture_insertions(program, cell, sites, writes);
            }
            result.demand.extend(proof.demand.clone());
            result.calls.extend(proof.calls);
            // A literal map can follow a delete. For a put only the
            // inserted member qualifies, never the other keys.
            let closed = proof.reaching.get(&cell).is_some_and(|sites| {
                sites.iter().all(|site| {
                    lists
                        .get(&(cell, *site))
                        .is_some_and(|fields| fields.names.is_some() || fields.map_put.is_some())
                })
            });
            if keywords || closed {
                result.reaching.extend(proof.reaching);
                result.startup.extend(proof.startup);
                for &site in proof.demand.keys() {
                    if let Some(&list) = lists.get(&site) {
                        result.lists.insert(site, list.clone());
                    }
                }
            }
        }
    }
    result
}

// First assume every forwarded snapshot is observable. If a later
// replacement makes a store irrelevant, drop only that store's demand
// on its input. Independent reads keep their original demands.
fn trace_reads(
    program: &Program,
    cell: usize,
    mut reads: BTreeMap<Site, Demand>,
    forwarded: Vec<(Site, Site, super::Selection)>,
) -> Option<Usage> {
    if forwarded.is_empty() {
        return Proof::run(program, cell, reads);
    }
    let mut all = reads.clone();
    for (input, _, fields) in &forwarded {
        let d = all.get_mut(input)?;
        d.first = true;
        d.fields.insert(fields.clone());
    }
    let proof = Proof::run(program, cell, all)?;
    let mut changed = false;
    for (input, store, fields) in forwarded {
        if proof.demand.get(&(cell, store)) == Some(&Demand::default()) {
            changed = true;
        } else {
            let d = reads.get_mut(&input)?;
            d.first = true;
            d.fields.insert(fields);
        }
    }
    if changed {
        Proof::run(program, cell, reads)
    } else {
        Some(proof)
    }
}

// The lowered assignment holds the read in a case subject. A second
// use of the variable can still see the old field after the write.
fn bound_map_input(expr: &super::TypedExpr) -> Option<(u32, &super::TypedExpr)> {
    let ExprKind::Case {
        subjects, clauses, ..
    } = &expr.kind
    else {
        return None;
    };
    let ([input], [clause]) = (subjects.as_slice(), clauses.as_slice()) else {
        return None;
    };
    if !clause.guards.is_empty() || !clause.checks.is_empty() {
        return None;
    }
    let [(version, value)] = clause.bindings.as_slice() else {
        return None;
    };
    if !matches!(&value.kind,ExprKind::CaseValue{subject:0,steps} if steps.is_empty()) {
        return None;
    }
    matches!(input.kind, ExprKind::EnvRead { .. } | ExprKind::Call(..)).then_some((*version, input))
}

impl Usage {
    // No startup choice exists for a newly inserted key. A computed
    // update may preserve or insert it. Rebuild the field from reaching
    // writes only if each store puts an atom into this same setting and
    // each reaching site supplied its own concrete value to the trace.
    fn capture_insertions(
        &mut self,
        program: &Program,
        cell: usize,
        sites: &BTreeSet<Site>,
        writes: &Writes,
    ) {
        use super::super::super::sources::{Key, Side};
        let entry = &program.application_env[cell];
        let Some(inserted) = entry
            .keyword_assignments
            .as_ref()
            .and_then(|m| m.map_insertions.as_ref())
        else {
            return;
        };
        let Some(crate::shapes::Shape::Map(_, Some(initial))) = entry
            .initial
            .as_ref()
            .and_then(|v| program.shapes.get(v.ty))
        else {
            return;
        };
        let candidates = inserted
            .keys()
            .flatten()
            .filter(|name| !initial.contains_key(*name))
            .collect::<Vec<_>>();
        if candidates.is_empty() {
            return;
        }
        let mut seen = BTreeSet::new();
        for (id, source, site) in writes {
            if cell != *id || !sites.contains(&site.store) {
                continue;
            }
            if let Source::Member(key, _, value, Side::Both) = source {
                if site.caller.is_some()
                    || matches!(key, Key::Parameter(_))
                    || !matches!(value.as_ref(), Source::Stored(_, Some(_)))
                {
                    return;
                }
                seen.insert(site.store);
            }
        }
        if sites.is_subset(&seen) {
            self.inserted.extend(
                candidates
                    .into_iter()
                    .map(|name| (cell, vec![name.clone()])),
            );
        }
    }
}
