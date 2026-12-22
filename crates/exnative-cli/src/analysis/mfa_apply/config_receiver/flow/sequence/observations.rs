//! Losing track of a read does not prove its value was discarded.
//! In particular, a message, an ETS row or a server's init argument
//! can carry a snapshot to a receiver after the cell is overwritten.
use super::{Demand, ExprKind, Site, TypedExpr};
use crate::analysis::MatchFailure;
use std::collections::BTreeMap;

fn subject(expr: &TypedExpr) -> bool {
    matches!(&expr.kind, ExprKind::CaseValue { subject: 0, steps } if steps.is_empty())
}

// IO.inspect returns its input. Only a discarded result with the
// built-in renderer is evidence that the input cannot escape.
fn printed(expr: &TypedExpr) -> Option<&TypedExpr> {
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
                let cell = super::super::calls::direct_getter(expr)?;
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
