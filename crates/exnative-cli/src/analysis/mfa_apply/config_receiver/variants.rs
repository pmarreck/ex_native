//! Match each union member to the one closure that created its environment.
//! Shape order is independent of source order. Two paths creating the same
//! closure with different environments cannot be distinguished by a tag.
use super::{ExprKind, TypedExpr};
use crate::shapes::{Shape, Shapes};
use std::collections::BTreeMap;

pub(super) fn environments<'a>(shapes: &Shapes, expr: &'a TypedExpr) -> Option<Vec<&'a TypedExpr>> {
    let ExprKind::Case { clauses, .. } = &expr.kind else {
        return None;
    };
    let Shape::Union(members) = shapes.get(expr.ty)? else {
        return None;
    };
    if members.len() != clauses.len() {
        return None;
    }
    let mut sites = BTreeMap::new();
    for clause in clauses {
        let body = &clause.body;
        if !clause.bindings.is_empty()
            || !matches!(
                shapes.get(body.ty),
                Some(Shape::Closure { .. } | Shape::Function { .. })
            )
            || sites.insert(body.ty.canonical_key(), body).is_some()
        {
            return None;
        }
    }
    members
        .iter()
        .map(|ty| sites.remove(&ty.canonical_key()))
        .collect()
}

/// Both invoke_variants and apply_values bind the function as subject
/// zero. A list-pattern check in apply selects the argument count, never
/// the closure environment. BadArity branches raise before returning a
/// module. Every other branch must be understood by the caller.
#[cfg(feature = "independent")]
pub(super) fn invocation_member(
    shapes: &Shapes,
    callee: &TypedExpr,
    clause: &crate::analysis::CaseClause,
) -> Option<Option<usize>> {
    use crate::analysis::MatchCheck;
    if !clause.bindings.is_empty() || !clause.guards.is_empty() {
        return None;
    }
    let (member, rest) = match (shapes.get(callee.ty)?, clause.checks.as_slice()) {
        (Shape::Union(members), [MatchCheck::Variant { value, member, id }, rest @ ..])
            if member == id
                && *member < members.len()
                && matches!(&value.kind, ExprKind::CaseValue { subject: 0, steps } if steps.is_empty()) =>
        {
            (Some(*member), rest)
        }
        (Shape::Closure { .. }, rest) => (None, rest),
        _ => return None,
    };
    match rest {
        [] if member.is_some() => Some(member),
        [
            MatchCheck::ListPrefix {
                value, exact: true, ..
            },
        ] if matches!(&value.kind, ExprKind::CaseValue { subject: 1, steps } if steps.is_empty()) => {
            Some(member)
        }
        [
            MatchCheck::Variant {
                value: list, id, ..
            },
            MatchCheck::ListPrefix {
                value, exact: true, ..
            },
        ] if matches!(&list.kind, ExprKind::CaseValue { subject: 1, steps } if steps.is_empty())
            && matches!(&value.kind, ExprKind::CaseValue { subject: 1, steps }
                if matches!(steps.as_slice(), [crate::analysis::MatchStep::Variant(slot)] if slot == id)) =>
        {
            Some(member)
        }
        _ => None,
    }
}
