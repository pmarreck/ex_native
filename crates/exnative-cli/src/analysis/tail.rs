use super::{Dispatcher, ExprKind, FunctionId, FunctionTail, Program, TailMechanism, TypedExpr};
use crate::analysis::Capability;
use crate::diagnostic::Diagnostic;
use std::collections::{BTreeMap, BTreeSet};

type Graph = BTreeMap<FunctionId, BTreeSet<FunctionId>>;

pub(super) fn lower(
    program: &mut Program,
    recursive: &BTreeSet<FunctionId>,
) -> Result<(), Diagnostic> {
    if recursive.is_empty() {
        return Ok(());
    }
    let mut forward = Graph::new();
    let mut backward = Graph::new();
    for (id, function) in &program.functions {
        function.body.walk(&mut |expr| {
            if let ExprKind::Call(target, _) = &expr.kind {
                forward
                    .entry(id.clone())
                    .or_default()
                    .insert(target.clone());
                backward
                    .entry(target.clone())
                    .or_default()
                    .insert(id.clone());
            }
        });
    }
    let mut lowered = BTreeSet::new();
    for id in recursive {
        if lowered.contains(id) {
            continue;
        }
        let incoming = reachable(&backward, id);
        let outgoing = reachable(&forward, id);
        let members: BTreeSet<_> = incoming.intersection(&outgoing).cloned().collect();
        lower_cycle(program, id, &members)?;
        lowered.extend(members);
    }
    Ok(())
}

fn reachable(graph: &Graph, start: &FunctionId) -> BTreeSet<FunctionId> {
    let mut seen = BTreeSet::new();
    let mut visit = vec![start.clone()];
    while let Some(node) = visit.pop() {
        if seen.insert(node.clone())
            && let Some(neighbors) = graph.get(&node)
        {
            visit.extend(neighbors.iter().cloned());
        }
    }
    seen
}

fn lower_cycle(
    program: &mut Program,
    root: &FunctionId,
    members: &BTreeSet<FunctionId>,
) -> Result<(), Diagnostic> {
    let function = &program.functions[root];
    let results: BTreeMap<_, _> = members
        .iter()
        .map(|id| (id, program.functions[id].body.ty))
        .collect();
    let mismatched_result = results
        .values()
        .any(|&ty| !program.shapes.same_repr(ty, function.body.ty));
    let suspending = program.suspending.contains(root);
    let (capability, mechanism) = if members.len() == 1 {
        (
            Capability::TAIL_LOOP,
            TailMechanism::Loop(
                function
                    .params
                    .iter()
                    .map(|(version, _)| *version)
                    .collect(),
            ),
        )
    } else if !suspending
        && !mismatched_result
        && members.iter().all(|id| {
            program.functions[id]
                .params
                .iter()
                .map(|(_, ty)| program.shapes.repr(*ty))
                .eq(function
                    .params
                    .iter()
                    .map(|(_, ty)| program.shapes.repr(*ty)))
        })
    {
        (Capability::TAIL_BECOME, TailMechanism::Become)
    } else {
        (
            Capability::TAIL_DISPATCHER,
            TailMechanism::Dispatch(program.dispatchers.len()),
        )
    };

    let mut has_tail = false;
    let mut retained_call = None;
    let mut invalid_transfer = None;
    for id in members {
        let function = program
            .functions
            .get_mut(id)
            .expect("reachable cycle member");
        has_tail |= mark_tail(&mut function.body, members, &mechanism);
        let caller_results = program.shapes.alternatives(&function.body.ty);
        function.body.walk(&mut |expr| {
            if mismatched_result
                && let ExprKind::TailCall { target, .. } = &expr.kind
                && !program
                    .shapes
                    .alternatives(&results[target])
                    .iter()
                    .all(|ty| program.shapes.contains_repr(caller_results, *ty))
            {
                invalid_transfer.get_or_insert_with(|| expr.span.clone());
            }
            if retained_call.is_none()
                && let ExprKind::Call(target, _) = &expr.kind
                && members.contains(target)
            {
                retained_call = Some(id);
            }
        });
    }
    if let Some(caller) = retained_call {
        record_cycle(program, caller, Capability::NON_TAIL_RECURSION);
        if suspending {
            program.boxed_futures.extend(members.iter().cloned());
        }
    }
    if let Some(span) = invalid_transfer {
        return Err(Diagnostic::error(
            "EXN-TYPE-UNRESOLVED",
            "callee result layouts are outside the native tail caller's inferred result",
        )
        .at(&span));
    }
    if has_tail {
        if matches!(mechanism, TailMechanism::Dispatch(_)) {
            let result = program.shapes.union(results.values().copied());
            program.dispatchers.push(Dispatcher {
                members: members.iter().cloned().collect(),
                result,
            });
            if mismatched_result {
                record_cycle(program, root, Capability::TAIL_DISPATCHER_RESULT_UNION);
            }
        }
        for id in members {
            let function = program
                .functions
                .get_mut(id)
                .expect("reachable cycle member");
            function.tail = match &mechanism {
                TailMechanism::Loop(_) => FunctionTail::Loop,
                TailMechanism::Become => FunctionTail::Ordinary,
                TailMechanism::Dispatch(index) => FunctionTail::Dispatch(*index),
            };
        }
        record_cycle(program, root, capability);
    }
    Ok(())
}

fn record_cycle(program: &mut Program, source: &FunctionId, capability: Capability) {
    let mut path = program.reachability.functions[&source.to_string()].clone();
    path.push(capability.into());
    program
        .reachability
        .capabilities
        .entry(capability)
        .or_insert(path);
}

fn mark_tail(
    expr: &mut TypedExpr,
    members: &BTreeSet<FunctionId>,
    mechanism: &TailMechanism,
) -> bool {
    match &mut expr.kind {
        ExprKind::Call(id, args) if members.contains(id) => {
            expr.kind = ExprKind::TailCall {
                target: id.clone(),
                args: std::mem::take(args),
                mechanism: mechanism.clone(),
            };
            true
        }
        ExprKind::Block(items) => match TypedExpr::block_tail(items) {
            Some(tail) => mark_tail(&mut items[tail], members, mechanism),
            None => false,
        },
        // Every clause's tail call is marked, so these must not stop at the
        // first clause that has one, as `any` would.
        ExprKind::Case { clauses, .. } => {
            let mut found = false;
            for clause in clauses.iter_mut() {
                found |= mark_tail(&mut clause.body, members, mechanism);
            }
            found
        }
        ExprKind::Cond(clauses) => {
            let mut found = false;
            for (_, body) in clauses.iter_mut() {
                found |= mark_tail(body, members, mechanism);
            }
            found
        }
        ExprKind::ShortBoolean(_, _, right) => mark_tail(right, members, mechanism),
        ExprKind::ActorWait { after, .. } => mark_tail(after, members, mechanism),
        ExprKind::ActorReceive { matcher, after, .. } => {
            let matched = mark_tail(matcher, members, mechanism);
            let expired = after
                .as_mut()
                .is_some_and(|(_, body)| mark_tail(body, members, mechanism));
            matched || expired
        }
        _ => false,
    }
}
