//! Identify which settings need a backward pass and which reads can reach dispatch.
use super::{
    BTreeMap, BTreeSet, Demand, ExprKind, FunctionId, Position, Program, Proof, Side, Site, Source,
    Summary, Usage, Writes,
};
struct BoundMap {
    input: Site,
    uses: usize,
    updates: usize,
    copy_stores: usize,
    update_stores: usize,
    projections: Vec<super::Selection>,
}

pub(in super::super) fn usage(
    program: &Program,
    summaries: &BTreeMap<FunctionId, Summary<'_>>,
    writes: &Writes,
    boot_set: &BTreeSet<usize>,
) -> Usage {
    let lists: BTreeMap<_, _> = summaries
        .values()
        .flat_map(|s| s.lists.iter().map(|(&k, v)| (k, v)))
        .collect();
    let candidates: BTreeSet<_> = writes
        .iter()
        .filter_map(|(cell, source, _)| {
            (matches!(source, Source::Member(..) | Source::Values(..))
                || matches!(source, Source::Cell(i, None, keys, _) if keys.is_empty() && (i != cell || program.application_env[*cell].application_writes.iter()
                    .any(|(_, ty)| program.shapes.is_list_domain(ty.ty())))))
            .then_some(*cell)
        })
        .chain(lists.keys().map(|(cell, _)| *cell))
        .collect();
    let mut result = Usage::default();
    // Account for every use before narrowing a bound snapshot.
    // Any other use could expose the entire snapshot.
    let mut projected = BTreeMap::new();
    let mut inputs = BTreeSet::new();
    let mut atoms = BTreeMap::new();
    let mut escaped = BTreeSet::new();
    let mut updates = BTreeMap::new();
    let mut counts = repeated::Counts::default();
    for (id, f) in &program.functions {
        // Record the single-use map bindings in this same traversal.
        // Walking the whole remaining body once per assignment would
        // make a chain of assignments quadratic.
        let mut bound = BTreeMap::<u32, Option<BoundMap>>::new();
        let mut local = BTreeSet::new();
        f.body.walk(&mut |expr| {
            counts.record(expr, id == &program.entry);
            // walk visits parents before children. A binding or direct
            // call can account for a child before it is visited. Escape
            // is independent of the setting being checked.
            super::observations::local_closures(expr, program, &mut local);
            if let Some(
                crate::shapes::Shape::Function { id, .. }
                | crate::shapes::Shape::Closure { id, .. },
            ) = program.shapes.get(expr.ty)
                && !local.remove(&std::ptr::from_ref(expr))
            {
                escaped.insert(id.clone());
            }
            // Store the type of the whole value, including branches
            // for which no individual source occurrence was recovered.
            let (action, args) = match &expr.kind {
                ExprKind::EnvironmentCall(call) => (&call.action.kind, call.arguments.as_slice()),
                kind => (kind, &[][..]),
            };
            if matches!(action, ExprKind::EnvWrite { value: None, .. }) {
                result.deletes.insert(std::ptr::from_ref(expr));
            }
            let mut record = |cell, value: &super::TypedExpr| {
                let actual = match value.kind {
                    ExprKind::EnvironmentArgument { index, .. } => &args[index],
                    _ => value,
                };
                if let Some(types) = summaries[id].atom_choices(actual, value.ty) {
                    atoms.insert((cell, std::ptr::from_ref(expr)), types);
                }
                let Some(list) = lists.get(&(cell, std::ptr::from_ref(expr))) else {
                    return;
                };
                if let Some(source) = list.map_source
                    && source != cell
                {
                    match actual.kind {
                        ExprKind::Variable(v) => {
                            if let Some(Some(binding)) = bound.get_mut(&v) {
                                binding.copy_stores += 1;
                            }
                        }
                        ExprKind::EnvRead { .. } => {
                            inputs.insert(std::ptr::from_ref(actual));
                        }
                        _ => (),
                    }
                }
                if list.map_put.is_some()
                    && let ExprKind::MapPut { map, .. } = &actual.kind
                    && let ExprKind::Variable(v) = map.kind
                    && let Some(Some(binding)) = bound.get_mut(&v)
                {
                    binding.update_stores += 1;
                }
            };
            match action {
                ExprKind::EnvWrite {
                    cell,
                    value: Some(value),
                    ..
                } => record(*cell, value),
                ExprKind::EnvBatchWrite { cells, values, .. } => {
                    for ((cell, _), value) in cells.iter().zip(values) {
                        record(*cell, value);
                    }
                }
                _ => {}
            }
            if let Some((version, input)) = bound_map_input(expr) {
                bound
                    .entry(version)
                    .and_modify(|entry| *entry = None)
                    .or_insert_with(|| {
                        Some(BoundMap {
                            input: std::ptr::from_ref(input),
                            uses: 0,
                            updates: 0,
                            copy_stores: 0,
                            update_stores: 0,
                            projections: Vec::new(),
                        })
                    });
            }
            if let ExprKind::Variable(v) = expr.kind
                && let Some(Some(binding)) = bound.get_mut(&v)
            {
                binding.uses += 1;
            }
            if let ExprKind::MapGet { map, key, .. }
            | ExprKind::MapGetRequired { map, key, .. }
            | ExprKind::MapFetch { map, key, .. } = &expr.kind
                && let ExprKind::Variable(v) = map.kind
                && let Some(Some(binding)) = bound.get_mut(&v)
                && let Some(name) = program.shapes.singleton_atom(key.ty)
            {
                binding
                    .projections
                    .push(super::Selection::named(name.to_owned()));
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
                                super::super::calls::snapshot_getter(&f.body).is_none()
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
            // Capturing a snapshot consumes a use in the caller. Count
            // it as an update only if the corresponding parameter is
            // used solely as the original map of a single Map.put.
            if let ExprKind::Tuple(fields) = &expr.kind
                && !bound.is_empty()
                && let Some(crate::shapes::Shape::Closure {
                    id,
                    captures_after_arguments,
                    ..
                }) = program.shapes.get(expr.ty)
                && let Some(function) = program.functions.get(id)
                && fields.len() <= function.params.len()
                && fields
                    .iter()
                    .any(|e| matches!(e.kind,ExprKind::Variable(v) if bound.contains_key(&v)))
            {
                let positions = updates
                    .entry(id)
                    .or_insert_with(|| update_parameters(function));
                let start = if *captures_after_arguments {
                    function.params.len() - fields.len()
                } else {
                    0
                };
                for (i, field) in fields.iter().enumerate() {
                    if let ExprKind::Variable(v) = field.kind
                        && let Some(Some(binding)) = bound.get_mut(&v)
                        && positions.contains(&(i + start))
                    {
                        binding.updates += 1;
                    }
                }
            }
            if let ExprKind::MapPut { map, .. } = &expr.kind {
                inputs.insert(std::ptr::from_ref(map.as_ref()));
                if let ExprKind::Variable(v) = map.kind
                    && let Some(Some(binding)) = bound.get_mut(&v)
                {
                    binding.updates += 1;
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
        for binding in bound.into_values().flatten() {
            let stores = binding.copy_stores + binding.updates;
            if stores != 0
                && binding.uses == stores + binding.projections.len()
                && (binding.updates == binding.update_stores
                    || (binding.updates == 1 && binding.copy_stores == 0))
            {
                inputs.insert(binding.input);
                if !binding.projections.is_empty() {
                    projected.insert(binding.input, binding.projections);
                }
            }
        }
    }
    let mut candidates = candidates;
    // A conditional runtime.exs setting can select a getter default
    // even in a program without any subsequent writes.
    candidates.extend(
        summaries
            .values()
            .flat_map(|s| &s.fallbacks)
            .map(|(cell, _, _)| *cell)
            .filter(|cell| {
                program.application_env[*cell].initial.is_none() && !boot_set.contains(cell)
            }),
    );
    // The runtime loader also contains EnvWrite nodes. Its possible
    // replacements are already included in the startup choices. Only
    // application stores can supersede those choices after startup.
    candidates.extend(atoms.keys().filter_map(|(cell, _)| {
        program.application_env[*cell]
            .written_by_application
            .then_some(*cell)
    }));
    let mut defaults = super::copies::Fallbacks::new();
    for (target, source, _) in summaries.values().flat_map(|s| &s.fallbacks) {
        if let Source::Cell(input, _, _, Some(_)) = source {
            defaults
                .entry(*input)
                .or_default()
                .insert((*target, source));
        }
    }
    let mut unused = BTreeSet::new();
    for cell in super::copies::destination_first(candidates, &lists, &defaults) {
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
        let mut selected = BTreeSet::new();
        let mut forwarded = Vec::new();
        let mut restores = BTreeSet::new();
        let receivers = summaries
            .values()
            .flat_map(|s| s.receivers.keys().map(|(source, _)| (source, None)));
        let copies = writes.iter().filter_map(|(target, source, site)| {
            Some((
                source.copied_root()?,
                Some((*target, site.store, source.copied_fields())),
            ))
        });
        // A module fetched into a list observes the scalar setting at
        // the fetch, even if dispatch happens after another assignment.
        let items = writes.iter().filter_map(|(_, source, _)| match source {
            Source::Values(_, _, item) if matches!(item.as_ref(), Source::Cell(..)) => {
                Some((item.as_ref(), None))
            }
            _ => None,
        });
        let backups = result
            .fallback_reads(&defaults, cell, &unused)
            .map(|source| (source, None));
        for (source, copied) in receivers.chain(copies).chain(items).chain(backups) {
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
                let direction = match position {
                    Some(Position::Collected) => Side::Last,
                    None => Side::First,
                    Some(Position::Row(_) | Position::Every) => Side::Each,
                };
                // Writing a whole list back to its own setting preserves
                // the snapshot at this getter, including its default.
                if keywords
                    && position.is_none()
                    && keys.is_empty()
                    && let Some((target, store, None)) = copied
                    && target == cell
                {
                    restores.insert((*site, store));
                    continue;
                }
                if let Some((target, store, None)) = copied
                    && keys.is_empty()
                    && position.is_none()
                    && inputs.contains(site)
                    && let Some(fields) = result.copy_fields(target, store, cell)
                {
                    // Preserve an explicit empty read for a discarded
                    // snapshot. A missing read means it might escape.
                    if let Some(independent) = projected.get(site) {
                        use_at.first = true;
                        use_at.fields.extend(
                            independent
                                .iter()
                                .cloned()
                                .map(|field| (field, Side::First)),
                        );
                    }
                    if !fields.is_empty() {
                        use_at.first = true;
                        use_at
                            .fields
                            .extend(fields.iter().cloned().map(|field| (field, Side::First)));
                        use_at.snapshots.insert(site.addr());
                    }
                    continue;
                }
                if let Some(key) = keys.first() {
                    if copied.is_none()
                        && let Some(name) = key.literal()
                    {
                        selected.insert(name);
                    }
                    use_at.fields.insert((key.clone(), direction));
                    use_at.snapshots.insert(site.addr());
                } else if let Some((target, store, Some(fields))) = copied
                    && inputs.contains(site)
                {
                    // Projected fields remain live even if the store is
                    // dead. They were selected from the original snapshot.
                    if let Some(fields) = projected.get(site) {
                        use_at.first = true;
                        use_at
                            .fields
                            .extend(fields.iter().cloned().map(|field| (field, Side::First)));
                    }
                    if target == cell && position.is_none() {
                        forwarded.push((*site, store, fields));
                        continue;
                    }
                    use_at.fields.insert((fields, direction));
                } else {
                    use_at.unknown = true;
                    if position.is_none() {
                        use_at.snapshots.insert(site.addr());
                    }
                }
                match position {
                    Some(Position::Collected) => use_at.last = true,
                    None => use_at.first = true,
                    Some(Position::Row(_) | Position::Every) => {
                        use_at.snapshots.insert(site.addr());
                        use_at.first = true;
                        use_at.last = true;
                        use_at.every = true;
                    }
                }
            }
        }
        if reads.is_empty() {
            unused.insert(cell);
            continue;
        }
        if reads.values().any(|usage| usage.every) {
            result.iterated.insert(cell);
        }
        if let Some(proof) = trace_reads(program, cell, reads, forwarded, &restores, &escaped) {
            if let Some(sites) = proof.reaching.get(&cell) {
                // The layout pass has already joined every possible
                // assignment into the startup fields. Undo that join
                // when all map reads precede every reaching update.
                if sites.is_empty()
                    && program.application_env[cell]
                        .initial
                        .as_ref()
                        .is_some_and(|initial| {
                            matches!(
                                program.shapes.get(initial.ty),
                                Some(crate::shapes::Shape::Map(..))
                            )
                        })
                {
                    result.restored_maps.insert(cell);
                }
                // Each whole-map copy adds a demand at the original
                // fetch. An earlier store supplying any such snapshot
                // would therefore be in the reaching set as well.
                if !sites.is_empty()
                    && sites.iter().all(|site| {
                        lists
                            .get(&(cell, *site))
                            .is_some_and(|list| list.map_source == Some(cell))
                    })
                    && proof.startup.get(&cell).is_some_and(|seen| seen.unknown)
                {
                    result.restored_maps.insert(cell);
                }
                repeated::record(program, &counts, cell, writes, &lists, &mut result);
                result.capture_insertions(program, cell, sites, writes, &selected);
                scalars::record(
                    &mut result,
                    cell,
                    program,
                    &proof,
                    &atoms,
                    summaries,
                    boot_set.contains(&cell),
                );
            }
            result.demand.extend(proof.demand.clone());
            result.calls.extend(proof.calls);
            // A literal map can follow a delete. For a put only the
            // inserted member qualifies, never the other keys.
            let closed = proof.reaching.get(&cell).is_some_and(|sites| {
                sites.iter().all(|site| {
                    lists.get(&(cell, *site)).is_some_and(|fields| {
                        fields.map_source.is_some_and(|source| source != cell)
                            || fields.computed_map
                            || fields.names.is_some()
                            || fields.map_put.is_some()
                    })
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

// The capture and its use are in different functions. Resolve by
// parameter position, never by comparing caller and callee versions.
fn update_parameters(function: &crate::analysis::LoweredFunction) -> BTreeSet<usize> {
    let mut uses = BTreeMap::<u32, usize>::new();
    let mut updates = BTreeSet::new();
    let mut shadowed = BTreeSet::new();
    function.body.walk(&mut |expr| match &expr.kind {
        ExprKind::Variable(v) => *uses.entry(*v).or_default() += 1,
        ExprKind::MapPut { map, .. } => {
            if let ExprKind::Variable(v) = map.kind {
                updates.insert(v);
            }
        }
        ExprKind::Case { clauses, .. } => {
            for clause in clauses {
                for (version, _) in &clause.bindings {
                    shadowed.insert(*version);
                }
            }
        }
        _ => {}
    });
    function
        .params
        .iter()
        .enumerate()
        .filter_map(|(i, (v, _))| {
            (updates.contains(v) && !shadowed.contains(v) && uses.get(v) == Some(&1)).then_some(i)
        })
        .collect()
}

mod forwarded;
mod repeated;
mod scalars;
use forwarded::trace_reads;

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
