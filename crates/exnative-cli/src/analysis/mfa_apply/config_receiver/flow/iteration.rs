//! A list comprehension can call every matching keyword value, including
//! duplicates hidden by both a first lookup and a last-wins collector.
use super::{ExprKind, MatchCheck, MatchStep, Source, Sources, Trace, TypedExpr, pair};
use std::collections::BTreeMap;

impl Trace<'_, '_> {
    pub(super) fn items(
        &self,
        incoming: Sources,
        body: &TypedExpr,
        vars: &BTreeMap<u32, Sources>,
    ) -> Sources {
        // Keyword.get_values already selected a field. Iterating a
        // keyword directly yields pairs instead.
        let mut items: Sources = incoming
            .iter()
            .filter_map(|s| match s {
                Source::Values(inner) => Some(*inner.clone()),
                _ => None,
            })
            .collect();
        let (keys, exclude) =
            selector(body, vars).unwrap_or_else(|| (Sources::from([Source::Unknown]), false));
        items.extend(pair(
            1,
            Source::matching_values(&incoming, &keys, exclude, self.paths),
        ));
        items
    }
}

fn selector(body: &TypedExpr, vars: &BTreeMap<u32, Sources>) -> Option<(Sources, bool)> {
    let ExprKind::Case {
        subjects, clauses, ..
    } = &body.kind
    else {
        return None;
    };
    let [item] = subjects.as_slice() else {
        return None;
    };
    let [clause] = clauses.as_slice() else {
        return None;
    };
    if !matches!(item.kind, ExprKind::ForItem { .. }) {
        return None;
    }
    let key_field = |expr: &TypedExpr| {
        matches!(&expr.kind,
        ExprKind::CaseValue { subject: 0, steps } if matches!(steps.as_slice(), [MatchStep::Field(0)]))
    };
    for check in &clause.checks {
        if let MatchCheck::Predicate(check) = check
            && let ExprKind::Compare(crate::compare::Comparison::ExactEqual, field, atom) =
                &check.kind
            && key_field(field)
            && let ExprKind::Atom(key) = &atom.kind
        {
            return Some((Sources::from([Source::Literal(key.clone())]), false));
        }
    }
    let ExprKind::ForFilter { condition, .. } = &clause.body.kind else {
        return None;
    };
    let ExprKind::Compare(op, left, right) = &condition.kind else {
        return None;
    };
    if !op.equality() {
        return None;
    }
    let bound_key = |expr: &TypedExpr| {
        matches!(expr.kind, ExprKind::Variable(v)
        if clause.bindings.iter().any(|(id,value)| *id == v && key_field(value)))
    };
    let other = match (bound_key(left), bound_key(right)) {
        (true, false) => right,
        (false, true) => left,
        _ => return None,
    };
    let keys = match &other.kind {
        ExprKind::Atom(key) => Sources::from([Source::Literal(key.clone())]),
        ExprKind::Variable(id) => vars.get(id).filter(|v| !v.is_empty())?.clone(),
        _ => return None,
    };
    Some((keys, op.negated()))
}
