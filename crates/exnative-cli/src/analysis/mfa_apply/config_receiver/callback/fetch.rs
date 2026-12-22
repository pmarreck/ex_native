//! Map.fetch/2 and :maps.find/2 return a tagged pair on success.
//! Only its value can carry a configured module through a match.
use super::{CallbackFallback, CallbackInput, CallbackValue, ExprKind, MatchStep, TypedExpr};
use crate::analysis::{MatchFailure, Projection};

fn value_path(steps: &[MatchStep]) -> bool {
    matches!(
        steps,
        [MatchStep::Field(1)] | [MatchStep::Variant(_), MatchStep::Field(1)]
    )
}

impl CallbackValue {
    pub(super) fn payload(&self, fallback: CallbackFallback) -> Option<Self> {
        let Self::Fetched(cell, key) = self else {
            return None;
        };
        Some(Self::Field(*cell, *key, fallback))
    }
}

impl CallbackInput {
    pub(in super::super) fn binding(&self, steps: &[MatchStep]) -> Option<Self> {
        match self {
            _ if steps.is_empty() => Some(self.clone()),
            Self::Value(pair) if value_path(steps) => {
                pair.payload(CallbackFallback::Raise).map(Self::Value)
            }
            _ => None,
        }
    }
}

pub(super) fn operands(expr: &TypedExpr) -> Option<(&TypedExpr, &TypedExpr, CallbackFallback)> {
    let ExprKind::MapFetch {
        map,
        key,
        hit: Some(_),
        ..
    } = &expr.kind
    else {
        return None;
    };
    // Extracting element 1 or matching the success pair raises on :error.
    Some((map, key, CallbackFallback::Raise))
}

pub(super) fn projection(expr: &TypedExpr) -> Option<(&TypedExpr, &TypedExpr, CallbackFallback)> {
    let (pair, default) = extraction(expr)?;
    let (map, key, _) = operands(pair)?;
    Some((map, key, default))
}

pub(super) fn saved(expr: &TypedExpr) -> Option<(&TypedExpr, CallbackFallback)> {
    extraction(expr).filter(|(pair, _)| matches!(pair.kind, ExprKind::Variable(_)))
}

fn extraction(expr: &TypedExpr) -> Option<(&TypedExpr, CallbackFallback)> {
    // A binding inside the closure captures the map, not the
    // result. Resolve only the case that consumes this exact binding.
    if let ExprKind::Case {
        subjects,
        clauses,
        failure: MatchFailure::Assignment(_),
        ..
    } = &expr.kind
        && let ([fetch], [clause]) = (subjects.as_slice(), clauses.as_slice())
        && clause.guards.is_empty()
        && clause.checks.is_empty()
        && let [(bound, input)] = clause.bindings.as_slice()
        && matches!(&input.kind, ExprKind::CaseValue { subject: 0, steps } if steps.is_empty())
        && matches!(fetch.kind, ExprKind::MapFetch { .. })
        && let Some((pair, default)) = saved(&clause.body)
        && matches!(pair.kind, ExprKind::Variable(v) if v == *bound)
    {
        return Some((fetch, default));
    }
    if let Some((pair, default, guarded)) = result(expr) {
        let fallback = if guarded {
            CallbackFallback::AtomGuard(default.ty.canonical_key())
        } else {
            CallbackFallback::Value(default.ty.canonical_key())
        };
        return Some((pair, fallback));
    }
    Some((source(expr)?, CallbackFallback::Raise))
}

// The pair may be saved or captured before its payload is extracted.
// Only the payload projection can consume this provenance.
pub(super) fn source(expr: &TypedExpr) -> Option<&TypedExpr> {
    match &expr.kind {
        ExprKind::Project {
            value,
            projection: Projection::TupleElement(1) | Projection::ActorTupleElement { index: 1, .. },
        } => Some(value),
        ExprKind::Case {
            subjects,
            clauses,
            failure: MatchFailure::Assignment(_),
            ..
        } => {
            let ([fetch], [clause]) = (subjects.as_slice(), clauses.as_slice()) else {
                return None;
            };
            let ExprKind::Variable(version) = clause.body.kind else {
                return None;
            };
            let (_, binding) = clause.bindings.iter().rev().find(|(v, _)| *v == version)?;
            let ExprKind::CaseValue { subject: 0, steps } = &binding.kind else {
                return None;
            };
            if !value_path(steps) {
                return None;
            }
            Some(fetch)
        }
        _ => None,
    }
}

// An is_atom/1 guard can become a variant check when the map also
// contains numbers. Retain it as a separate obligation. A guard on a
// different expression or a different variant is not equivalent.
pub(in super::super) fn selection(
    expr: &TypedExpr,
) -> Option<(&TypedExpr, &TypedExpr, &TypedExpr, bool)> {
    let (fetch, default, guarded) = result(expr)?;
    let (map, key, _) = operands(fetch)?;
    Some((map, key, default, guarded))
}

pub(in super::super) fn result(expr: &TypedExpr) -> Option<(&TypedExpr, &TypedExpr, bool)> {
    use crate::analysis::{Comparison, MatchCheck};
    let ExprKind::Case {
        subjects,
        clauses,
        module_subject: None,
        failure: MatchFailure::Case | MatchFailure::SourceCase,
        ..
    } = &expr.kind
    else {
        return None;
    };
    let ([fetch], [hit, miss]) = (subjects.as_slice(), clauses.as_slice()) else {
        return None;
    };

    if !hit.guards.is_empty()
        || !miss.guards.is_empty()
        || !miss.checks.is_empty()
        || !miss.bindings.is_empty()
        || !matches!(miss.body.kind, ExprKind::Atom(_))
    {
        return None;
    }
    // Matching a saved pair can also bind its existing variable to
    // the success variant. Only the payload may be returned.
    let ((version, value), extra) = hit.bindings.split_last()?;
    if !matches!(hit.body.kind, ExprKind::Variable(v) if v == *version) {
        return None;
    }
    let [
        MatchCheck::Variant {
            id, value: root, ..
        },
        MatchCheck::Predicate(test),
        refinement @ ..,
    ] = hit.checks.as_slice()
    else {
        return None;
    };
    if !extra.is_empty()
        && !matches!((extra, &fetch.kind),
            ([(bound, narrow)], ExprKind::Variable(v)) if bound == v &&
            matches!(&narrow.kind, ExprKind::CaseValue { subject: 0, steps }
                if matches!(steps.as_slice(), [MatchStep::Variant(slot)] if slot == id)))
    {
        return None;
    }
    let ExprKind::Compare(Comparison::ExactEqual, tag, expected) = &test.kind else {
        return None;
    };
    let step = |item: &TypedExpr, field| {
        matches!(&item.kind, ExprKind::CaseValue { subject: 0, steps }
        if matches!(steps.as_slice(), [MatchStep::Variant(slot), MatchStep::Field(n)] if slot == id && *n == field))
    };
    if !matches!(&root.kind, ExprKind::CaseValue {subject: 0, steps} if steps.is_empty())
        || !step(tag, 0)
        || !matches!(&expected.kind, ExprKind::Atom(atom) if atom == "ok")
    {
        return None;
    }
    let guarded = match refinement {
        [] if step(value, 1) => false,
        [
            MatchCheck::Variant {
                id: narrowed,
                value: payload,
                ..
            },
        ] if step(payload, 1)
            && value.ty.is_atom()
            && matches!(&value.kind, ExprKind::CaseValue {subject: 0, steps}
                if matches!(steps.as_slice(), [MatchStep::Variant(last)] if last == narrowed)) =>
        {
            true
        }
        _ => return None,
    };
    Some((fetch, &miss.body, guarded))
}
