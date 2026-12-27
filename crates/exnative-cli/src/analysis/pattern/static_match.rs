//! What the types of the subjects tell about a clause: a guard that is always
//! true, and patterns that never match.
use super::coverage::{case_guard_result, case_root_versions, subject_layout};
use super::{Analyzer, BooleanOp, Clause, ExprKind, Subject, Type, TypedExpr};

impl Analyzer<'_> {
    /// Whether a guard is true for every value its inputs' types allow:
    /// `true`, a type test that every alternative passes, or a conjunction
    /// of such guards, as Erlang writes `is_atom(M), is_list(A)`.
    pub(super) fn statically_true(&self, guard: &TypedExpr) -> bool {
        match &guard.kind {
            ExprKind::Atom(atom) => atom == "true",
            ExprKind::TypePredicate(predicate, input)
                if matches!(input.kind, ExprKind::Variable(_)) =>
            {
                self.shapes
                    .alternatives(&input.ty)
                    .iter()
                    .all(|&ty| predicate.result_for(ty, &self.shapes) == Some(true))
            }
            ExprKind::ShortBoolean(BooleanOp::And, left, right) => {
                self.statically_true(left) && self.statically_true(right)
            }
            ExprKind::HasFunctionArity(input, arity)
                if matches!(input.kind, ExprKind::Variable(_)) =>
            {
                let ExprKind::Integer(arity) = arity.kind else {
                    return false;
                };
                let alternatives = self.shapes.alternatives(&input.ty);
                usize::try_from(arity).is_ok_and(|arity| {
                    alternatives
                        .iter()
                        .all(|&ty| self.shapes.function_arity(ty) == Some(arity))
                })
            }
            // One side decides. The right one does only if the left one
            // cannot raise, which would fail the guard.
            ExprKind::ShortBoolean(BooleanOp::Or, left, right)
                if self.statically_true(left)
                    || (matches!(&left.kind, ExprKind::TypePredicate(_, input)
                        if matches!(input.kind, ExprKind::Variable(_)))
                        && self.statically_true(right)) =>
            {
                true
            }
            // The alternatives may pass different tests. Restrict this
            // proof to total predicates on the very same variable.
            ExprKind::ShortBoolean(BooleanOp::Or, left, right) => {
                let (ExprKind::TypePredicate(a, x), ExprKind::TypePredicate(b, y)) =
                    (&left.kind, &right.kind)
                else {
                    return false;
                };
                matches!((&x.kind, &y.kind), (ExprKind::Variable(v), ExprKind::Variable(w)) if v == w)
                    && self.shapes.alternatives(&x.ty).iter().all(|&ty| {
                        a.result_for(ty, &self.shapes) == Some(true)
                            || b.result_for(ty, &self.shapes) == Some(true)
                    })
            }
            _ => false,
        }
    }

    /// Notes the clause if its patterns cannot match these subjects, even
    /// without the clauses before it.
    pub(super) fn note_mismatch(&mut self, clause: &Clause, subjects: &[Subject]) {
        let mut pairs = clause.patterns.iter().zip(subjects);
        if pairs.any(|(pattern, subject)| {
            // The guards of a clause for one subject are about it.
            let mut versions = Vec::new();
            case_root_versions(pattern, &mut versions);
            let guards = if subjects.len() == 1 {
                clause.guards.as_slice()
            } else {
                &[]
            };
            let may_match = |ty: Type| {
                subject_layout(pattern, ty, &self.shapes)
                    && (guards.is_empty()
                        || guards.iter().any(|guard| {
                            case_guard_result(guard, &versions, ty, &self.shapes).may_succeed()
                        }))
            };
            let alternatives = self.shapes.alternatives(&subject.ty);
            !alternatives.iter().any(|&ty| may_match(ty))
        }) {
            self.note_impossible(&clause.body.id);
        }
    }
}
