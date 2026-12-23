//! What clauses read of their subjects.

use super::fields::Field;
use crate::analysis::{CaseClause, ExprKind, MatchCheck, MatchFailure, MatchStep, Type, TypedExpr};
use crate::shapes::{Shape, Shapes};
use std::collections::{BTreeMap, BTreeSet};

use super::Place;

/// The field of a subject that a pattern reads.
pub(super) fn bound_field(
    shapes: &Shapes,
    subject: Type,
    clause: &CaseClause,
    steps: &[MatchStep],
) -> Option<Field> {
    match (steps, shapes.get(subject)?) {
        ([MatchStep::Field(index)], Shape::Tuple(_)) => Some(Field::Element(*index)),
        ([MatchStep::Field(index)], Shape::Struct { fields, .. }) => {
            Some(Field::Name(fields.get(*index)?.0.clone()))
        }
        ([MatchStep::MapValue(id) | MatchStep::OwnedMapValue(id)], Shape::Map(..)) => {
            clause.checks.iter().find_map(|check| match check {
                MatchCheck::MapField { value, key, id: of, .. }
                | MatchCheck::MapFields { value, key, id: of, .. } if of == id
                    && matches!(&value.kind, ExprKind::CaseValue { steps, .. } if steps.is_empty()) =>
                {
                    match &key.kind {
                        ExprKind::Atom(name) => Some(Field::Name(name.clone())),
                        _ => None,
                    }
                }
                _ => None,
            })
        }
        _ => None,
    }
}

/// The variables that more than one of these expressions reads.
pub(super) fn shared_reads(items: &[&TypedExpr]) -> Vec<Place> {
    let mut seen = BTreeSet::new();
    let mut shared = Vec::new();
    for item in items {
        let mut reads = BTreeSet::new();
        item.walk(&mut |expr| match expr.kind {
            ExprKind::Variable(binding) => {
                reads.insert(Some(binding));
            }
            ExprKind::ForAccumulator => {
                reads.insert(None);
            }
            _ => {}
        });
        for place in reads {
            if !seen.insert(place) {
                shared.push(place);
            }
        }
    }
    shared
}

/// The parameters that a function clause may move into its binding.
pub(super) fn movable_subjects(
    clause: &CaseClause,
    subjects: &[TypedExpr],
    failure: &MatchFailure,
) -> BTreeMap<usize, String> {
    let mut moves = BTreeMap::new();
    if !matches!(failure, MatchFailure::Function(..)) || !clause.guards.is_empty() {
        return moves;
    }
    for (index, subject) in subjects.iter().enumerate() {
        let ExprKind::Variable(parameter) = subject.kind else {
            continue;
        };
        let mut readers = 0;
        let mut plain = 0;
        for (_, value) in &clause.bindings {
            value.walk(&mut |expr| {
                if let ExprKind::CaseValue { subject, steps } = &expr.kind
                    && *subject == index
                {
                    readers += 1;
                    plain += usize::from(steps.is_empty());
                }
            });
        }
        // The checks read the subject too, but they have all run by now.
        if readers == 1 && plain == 1 {
            moves.insert(index, format!("v{parameter}"));
        }
    }
    moves
}
