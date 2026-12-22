//! Runtime apply/3 lists every public function of the right name and
//! arity. A call that fails its first pattern in every clause cannot
//! read or write a setting in that body. Its arguments still execute.
use super::{ExprKind, FunctionId, Program, TypedExpr};
use crate::analysis::MatchCheck;
use crate::compare::Comparison;

pub(super) fn may_enter(program: &Program, id: &FunctionId, args: &[TypedExpr]) -> bool {
    if !args.iter().any(|arg| matches!(arg.kind, ExprKind::Atom(_))) {
        return true;
    }
    let Some(f) = program.functions.get(id) else {
        return true;
    };
    let ExprKind::Case {
        subjects, clauses, ..
    } = &f.body.kind
    else {
        return true;
    };
    // Only bare parameters can be inspected without evaluating a
    // potentially effectful subject or following a nested projection.
    if args.len() != f.params.len()
        || subjects.len() != f.params.len()
        || subjects.iter().zip(&f.params).any(
            |(subject, (slot, _))| !matches!(subject.kind, ExprKind::Variable(v) if v == *slot),
        )
    {
        return true;
    }
    clauses.iter().any(|clause| {
        let Some(MatchCheck::Predicate(test)) = clause.checks.first() else {
            return true;
        };
        let ExprKind::Compare(Comparison::ExactEqual, left, right) = &test.kind else {
            return true;
        };
        let ExprKind::CaseValue { subject, steps } = &left.kind else {
            return true;
        };
        // Compare the literal atom values emitted by the backend.
        // Removing Elixir prefixes here would conflate distinct atoms.
        !steps.is_empty()
            || !matches!(
                (args.get(*subject).map(|arg| &arg.kind), &right.kind),
                (Some(ExprKind::Atom(actual)), ExprKind::Atom(expected)) if actual != expected
            )
    })
}
