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
        f.body.walk(&mut |expr| {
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
        let receivers = summaries
            .values()
            .flat_map(|s| s.receivers.keys().map(|(source, _)| (source, None)));
        let copies = writes
            .iter()
            .filter_map(|(_, source, _)| Some((source.copied_root()?, source.copied_fields())));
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
                } else if let Some(fields) = copied
                    && inputs.contains(site)
                {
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
            && let Some(proof) = Proof::run(program, cell, reads)
        {
            result.demand.extend(proof.demand.clone());
            result.calls.extend(proof.calls);
            // A literal map can follow a delete. Only apply the replacement
            // proof when every reaching layout has known field names.
            let closed = proof.reaching.get(&cell).is_some_and(|sites| {
                sites.iter().all(|site| {
                    lists
                        .get(&(cell, *site))
                        .is_some_and(|fields| fields.names.is_some())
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
