//! Prove the identity of local map snapshots and closure parameters.
use super::super::TypedExpr;
use super::{BTreeMap, BTreeSet, ExprKind};

// The capture and its use are in different functions. Resolve by
// parameter position, never by comparing caller and callee versions.
pub(super) fn update_parameters(function: &crate::analysis::LoweredFunction) -> BTreeSet<usize> {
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

// The lowered assignment holds the read in a case subject. A second
// use of the variable can still see the old field after the write.
pub(super) fn bound_map_input(expr: &TypedExpr) -> Option<(u32, &TypedExpr)> {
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
