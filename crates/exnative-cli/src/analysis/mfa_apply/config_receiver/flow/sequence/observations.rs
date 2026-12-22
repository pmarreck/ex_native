//! Losing track of a read does not prove its value was discarded.
//! In particular, a message, an ETS row or a server's init argument
//! can carry a snapshot to a receiver after the cell is overwritten.
use super::{Demand, ExprKind, Site, TypedExpr};
use crate::analysis::MatchFailure;
use std::collections::BTreeMap;

fn subject(expr: &TypedExpr) -> bool {
    matches!(&expr.kind, ExprKind::CaseValue { subject: 0, steps } if steps.is_empty())
}

// Identify IO.inspect with a built-in renderer returning the original
// subject. Callers proving non-escape must also check that it is discarded.
pub(in crate::analysis::mfa_apply::config_receiver) fn printed(
    expr: &TypedExpr,
) -> Option<&TypedExpr> {
    let ExprKind::Case {
        subjects, clauses, ..
    } = &expr.kind
    else {
        return None;
    };
    let ([input], [clause]) = (subjects.as_slice(), clauses.as_slice()) else {
        return None;
    };
    if !clause.bindings.is_empty() || !clause.guards.is_empty() || !clause.checks.is_empty() {
        return None;
    }
    let ExprKind::Block(items) = &clause.body.kind else {
        return None;
    };
    let [output, result] = items.as_slice() else {
        return None;
    };
    let ExprKind::Puts(rendered, ..) = &output.kind else {
        return None;
    };
    let value = match &rendered.kind {
        ExprKind::InspectScalar(value)
        | ExprKind::InspectValue {
            value,
            custom: None,
            ..
        } => value,
        _ => return None,
    };
    (subject(value) && subject(result)).then_some(input)
}

// A discarded wrapper call can hide a printed lookup behind several
// getters. Each step must preserve the input without dispatching on it.
// Bound the search by the number of functions in case calls cycle.
pub(super) fn snapshot<'a>(
    mut expr: &'a TypedExpr,
    program: &'a super::Program,
) -> Option<(usize, Site)> {
    // A field lookup evaluates its input at the caller. Attribute the
    // discard to that read or its outermost wrapper, never the body of
    // a shared function whose other callers can dispatch on its result.
    let mut caller = None;
    let mut remaining = program.functions.len();
    loop {
        if let Some(input) = printed(expr) {
            expr = input;
            continue;
        }
        match &expr.kind {
            ExprKind::Call(id, args) if args.is_empty() => {
                caller.get_or_insert(std::ptr::from_ref(expr));
                remaining = remaining.checked_sub(1)?;
                expr = &program.functions.get(id)?.body;
            }
            ExprKind::Call(id, args) if program.functions.get(id)?.native_keyword_fetch => {
                let [input, key] = args.as_slice() else {
                    return None;
                };
                if !matches!(key.kind, ExprKind::Atom(_)) {
                    return None;
                }
                expr = input;
            }
            ExprKind::KeywordGet {
                list, key, default, ..
            } if matches!(key.kind, ExprKind::Atom(_))
                && default
                    .as_deref()
                    .is_none_or(|e| matches!(e.kind, ExprKind::Atom(_))) =>
            {
                expr = list;
            }
            _ => {
                let cell = super::super::calls::snapshot_getter(expr).or_else(|| {
                    super::super::calls::forwarded_default(expr).map(|(cell, _)| cell)
                })?;
                return Some((cell, caller.unwrap_or(std::ptr::from_ref(expr))));
            }
        }
    }
}

// A discarded List.first/last may receive a list through a helper
// that forwards its arguments to Keyword.get_values/2. Only follow
// the list input when the wrapper does no other work. The key and
// default expressions are still visited independently.
fn discarded_input<'a>(mut input: &'a TypedExpr, program: &super::Program) -> &'a TypedExpr {
    if let ExprKind::ListEndpoint { list, .. } = &input.kind {
        input = list;
    }
    if let ExprKind::Call(id, args) = &input.kind
        && let [list, _] = args.as_slice()
        && let Some(f) = program.functions.get(id)
    {
        let values = |id: &super::FunctionId| {
            id.module == "Keyword"
                && id.name == "get_values"
                && program.functions.get(id).is_some_and(|f| f.native_helper)
        };
        if values(id) {
            return list;
        }
        if let ExprKind::Call(target, inner) = &f.body.kind
            && values(target)
            && let ([(first, _), (second, _)], [a, b]) = (f.params.as_slice(), inner.as_slice())
            && matches!(a.kind, ExprKind::Variable(v) if v == *first)
            && matches!(b.kind, ExprKind::Variable(v) if v == *second)
        {
            return list;
        }
    }
    input
}

pub(super) fn record(
    expr: &TypedExpr,
    cell: usize,
    reads: &mut BTreeMap<Site, Demand>,
    program: &super::Program,
) {
    let mut discard = |input: &TypedExpr| {
        if let Some((observed, site)) = snapshot(discarded_input(input, program), program)
            && observed == cell
        {
            reads.entry(site).or_default();
        }
    };
    match &expr.kind {
        // A direct eager default is consumed only by this getter.
        // The receiver pass records its demand when it can be chosen.
        // Mark a known empty use otherwise, without dropping any
        // independent demand or suppressing evaluation of the input.
        ExprKind::Case {
            subjects,
            clauses,
            failure: MatchFailure::Unreachable,
            ..
        } if let ([input], [clause]) = (subjects.as_slice(), clauses.as_slice())
            && clause.checks.is_empty()
            && clause.bindings.is_empty()
            && clause.guards.is_empty()
            && matches!(input.kind, ExprKind::EnvRead { .. })
            && let ExprKind::EnvRead { absent, .. } = &clause.body.kind
            && absent.as_deref().is_none_or(subject) =>
        {
            discard(input);
        }
        ExprKind::Block(items) => {
            for item in items.iter().rev().skip(1) {
                discard(item);
            }
        }
        ExprKind::Case {
            subjects,
            clauses,
            failure: MatchFailure::Assignment(_),
            ..
        } => {
            let ([input], [clause]) = (subjects.as_slice(), clauses.as_slice()) else {
                return;
            };
            if !clause.checks.is_empty() || !clause.guards.is_empty() {
                return;
            }
            if clause.bindings.is_empty() && !subject(&clause.body) {
                discard(input);
                return;
            }
            let [(version, binding)] = clause.bindings.as_slice() else {
                return;
            };
            // A final match returns its subject even when the bound name
            // never occurs. The caller may send that result to a receiver.
            // Only a continuation with no use of the binding discards it.
            if subject(binding) && !subject(&clause.body) {
                let mut used = false;
                clause.body.walk(&mut |node| {
                    used |= matches!(node.kind, ExprKind::Variable(v) if v == *version);
                });
                if !used {
                    discard(input);
                }
            }
        }
        _ => {}
    }
}

// Walking a function value does not itself call the function. A direct
// invocation is already a call edge in the order proof. Exempt only the
// individual occurrences used for local binding and invocation. A second
// use in an argument, result or message still invalidates the proof.
pub(super) fn local_closures(
    expr: &TypedExpr,
    program: &super::Program,
    local: &mut std::collections::BTreeSet<Site>,
) {
    use crate::shapes::Shape;
    let target = |e: &TypedExpr| match program.shapes.get(e.ty) {
        Some(Shape::Closure { id, .. }) => Some(id),
        _ => None,
    };
    match &expr.kind {
        ExprKind::Case {
            subjects,
            clauses,
            failure: MatchFailure::Assignment(_),
            ..
        } => {
            let ([input], [clause]) = (subjects.as_slice(), clauses.as_slice()) else {
                return;
            };
            let [(_, binding)] = clause.bindings.as_slice() else {
                return;
            };
            if matches!(input.kind, ExprKind::Tuple(_))
                && target(input).is_some()
                && clause.checks.is_empty()
                && clause.guards.is_empty()
                && subject(binding)
                && target(binding) == target(input)
            {
                local.insert(std::ptr::from_ref(input));
                local.insert(std::ptr::from_ref(binding));
            }
        }
        ExprKind::Case {
            subjects,
            clauses,
            failure: MatchFailure::Case,
            ..
        } => {
            // A captured invocation binds the callee to extract its
            // environment before entering the lowered function. Require
            // the actual call edge. All arguments are visited separately.
            let ([callee], [clause]) = (subjects.as_slice(), clauses.as_slice()) else {
                return;
            };
            if let ExprKind::Call(id, _) = &clause.body.kind
                && target(callee) == Some(id)
                && clause.checks.is_empty()
                && clause.guards.is_empty()
                && clause.bindings.is_empty()
            {
                local.insert(std::ptr::from_ref(callee));
            }
        }
        ExprKind::Case {
            subjects,
            clauses,
            failure: MatchFailure::Unreachable,
            ..
        } => {
            // apply/2 checks the argument list before invoking a known
            // closure. A BadArity branch never passes the closure on.
            // Only account for the callee occurrence. A second use of the
            // same function anywhere in the list still counts as escape.
            let [callee, _] = subjects.as_slice() else {
                return;
            };
            let Some(target) = target(callee) else { return };
            let mut invoked = false;
            for clause in clauses {
                if matches!(clause.body.kind, ExprKind::BadArity { .. }) {
                    continue;
                }
                if !matches!(&clause.body.kind, ExprKind::Call(id, _) if id == target)
                    || super::super::super::variants::invocation_member(
                        &program.shapes,
                        callee,
                        clause,
                    ) != Some(None)
                {
                    return;
                }
                invoked = true;
            }
            if invoked {
                local.insert(std::ptr::from_ref(callee));
            }
        }
        ExprKind::Block(items) => {
            let [callee, call] = items.as_slice() else {
                return;
            };
            if let ExprKind::Call(id, _) = &call.kind
                && target(callee) == Some(id)
            {
                local.insert(std::ptr::from_ref(callee));
            }
        }
        _ => {}
    }
}
