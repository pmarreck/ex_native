use super::{Dispatcher, ExprKind, FunctionId, FunctionTail, Program, TailMechanism, TypedExpr};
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
    let result = function.body.ty;
    if members
        .iter()
        .any(|id| program.functions[id].body.ty != result)
    {
        return Err(Diagnostic::error(
            "EXN-TYPE-UNRESOLVED",
            "a native tail cycle requires one return representation",
        )
        .at(&function.body.span));
    }
    let (capability, mechanism) = if members.len() == 1 {
        (
            "tail-loop",
            TailMechanism::Loop(
                function
                    .params
                    .iter()
                    .map(|(version, _)| *version)
                    .collect(),
            ),
        )
    } else if members.iter().all(|id| {
        program.functions[id]
            .params
            .iter()
            .map(|(_, ty)| ty)
            .eq(function.params.iter().map(|(_, ty)| ty))
    }) {
        ("tail-become", TailMechanism::Become)
    } else {
        let dispatcher = program.dispatchers.len();
        program.dispatchers.push(Dispatcher {
            members: members.iter().cloned().collect(),
            result,
        });
        ("tail-dispatcher", TailMechanism::Dispatch(dispatcher))
    };
    let mut path = program.reachability.functions[&root.to_string()].clone();
    path.push(capability.into());
    program
        .reachability
        .capabilities
        .entry(capability.into())
        .or_insert(path);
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
        mark_tail(&mut function.body, members, &mechanism);
        let mut error = None;
        function.body.walk(&mut |expr| {
            if error.is_none()
                && let ExprKind::Call(target, _) = &expr.kind
                && members.contains(target)
            {
                let source = program.reachability.functions[&target.to_string()]
                    .last()
                    .expect("source function in reachability path");
                let mut diagnostic = Diagnostic::error(
                    "EXN-RECURSION",
                    format!("recursive call to {source} requires a tail position"),
                )
                .at(&expr.span);
                diagnostic.path = program.reachability.functions[&id.to_string()].clone();
                error = Some(diagnostic);
            }
        });
        if let Some(error) = error {
            return Err(error);
        }
    }
    Ok(())
}

fn mark_tail(expr: &mut TypedExpr, members: &BTreeSet<FunctionId>, mechanism: &TailMechanism) {
    match &mut expr.kind {
        ExprKind::Call(id, args) if members.contains(id) => {
            expr.kind = ExprKind::TailCall {
                target: id.clone(),
                args: std::mem::take(args),
                mechanism: mechanism.clone(),
            };
        }
        ExprKind::Block(items) => {
            if let Some(result) = items.last_mut() {
                mark_tail(result, members, mechanism);
            }
        }
        ExprKind::Case { clauses, .. } => {
            for clause in clauses {
                mark_tail(&mut clause.body, members, mechanism);
            }
        }
        ExprKind::Cond(clauses) => {
            for (_, body) in clauses {
                mark_tail(body, members, mechanism);
            }
        }
        ExprKind::ShortBoolean(_, _, right) => mark_tail(right, members, mechanism),
        _ => {}
    }
}
