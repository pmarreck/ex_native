//! Leaves out values that nothing takes: the result of the entry function,
//! those of the statements before the last one of a block, and those of
//! variables that nothing reads.
//!
//! The branches of such an expression no longer have to agree on a type
//! that holds each of their results. The code still runs, in the same order,
//! and an error leaves it as before. The analysis reports the types without
//! this, so it is a step of its own before the program is written.

use super::{
    CaseClause, ExprKind, FunctionId, MatchFailure, Program, Type, TypedExpr, effect_free,
};
use crate::shapes::Shapes;
use std::collections::HashMap;

impl Program {
    /// Visits every expression a fixed number of times, and a result again
    /// when it is discarded: O(expressions x nesting of blocks).
    pub(crate) fn leave_out_unused_values(&mut self) {
        let bodies = self.functions.iter_mut();
        leave_out_of(
            bodies.map(|(id, function)| (id, &mut function.body)),
            &self.entry,
            &self.shapes,
        );
    }
}

fn leave_out_of<'a>(
    bodies: impl Iterator<Item = (&'a FunctionId, &'a mut TypedExpr)>,
    entry: &FunctionId,
    shapes: &Shapes,
) {
    let mut entry_is_called = false;
    let mut result = None;
    for (id, body) in bodies {
        body.walk(&mut |expr| {
            entry_is_called |= matches!(
                &expr.kind,
                ExprKind::Call(target, _) | ExprKind::TailCall { target, .. } if target == entry
            );
        });
        if id == entry {
            result = Some(body);
        } else {
            Step::of(body, shapes).statements(body);
        }
    }
    if let Some(body) = result {
        let mut step = Step::of(body, shapes);
        // A call of the entry can take its result, or be the next round of a
        // loop.
        if !entry_is_called {
            step.discard(body);
        }
        step.statements(body);
    }
}

/// The step in one function.
struct Step<'a> {
    shapes: &'a Shapes,
    /// How often the code that is left reads each variable. Two variables
    /// with the same number count as one, so that both stay.
    reads: HashMap<u32, usize>,
}

impl<'a> Step<'a> {
    fn of(body: &TypedExpr, shapes: &'a Shapes) -> Self {
        let mut reads = HashMap::new();
        body.walk(&mut |expr| {
            if let ExprKind::Variable(binding) = expr.kind {
                *reads.entry(binding).or_default() += 1;
            }
        });
        Self { shapes, reads }
    }

    /// Discards what the statements inside of an expression leave, from its
    /// end to its start: a value that goes takes its reads along.
    fn statements(&mut self, expr: &mut TypedExpr) {
        match &mut expr.kind {
            ExprKind::Block(items) => {
                let taken = TypedExpr::block_tail(items);
                for (index, item) in items.iter_mut().enumerate().rev() {
                    self.statements(item);
                    if taken.is_some_and(|taken| index < taken) {
                        self.discard(item);
                    }
                }
            }
            ExprKind::Case {
                subjects, clauses, ..
            } => {
                for clause in clauses {
                    self.statements(&mut clause.body);
                }
                for subject in subjects.iter_mut().rev() {
                    self.statements(subject);
                }
                self.assignment(expr);
            }
            ExprKind::Cond(clauses) => {
                for (_, body) in clauses {
                    self.statements(body);
                }
            }
            ExprKind::ActorReceive { matcher, after, .. } => {
                self.statements(matcher);
                if let Some((_, body)) = after {
                    self.statements(body);
                }
            }
            ExprKind::ActorWait { after, .. } | ExprKind::NativeWait { after, .. } => {
                self.statements(after);
            }
            ExprKind::ActorSpawn { body, .. } => self.statements(body),
            _ => {}
        }
    }

    /// Makes an assignment to a variable that nothing reads a statement.
    fn assignment(&mut self, expr: &mut TypedExpr) {
        let unread = assigned(expr).is_some_and(|(binding, body)| {
            self.shapes.same_repr(expr.ty, body.ty)
                && self.reads.get(&binding).is_none_or(|reads| *reads == 0)
                && !body.reads_case_subject()
        });
        if !unread {
            return;
        }
        let ExprKind::Case {
            subjects, clauses, ..
        } = &mut expr.kind
        else {
            unreachable!("only a case is an assignment");
        };
        let (Some(mut subject), Some(clause)) = (subjects.pop(), clauses.pop()) else {
            unreachable!("an assignment has a subject and a clause");
        };
        self.discard(&mut subject);
        let body = clause.body;
        if matches!(subject.kind, ExprKind::Atom(_)) {
            *expr = body;
        } else if let ExprKind::Block(mut items) = body.kind {
            items.insert(0, subject);
            expr.kind = ExprKind::Block(items);
        } else {
            expr.kind = ExprKind::Block(vec![subject, body]);
        }
    }

    /// Makes the expression an atom, whatever its value was.
    fn discard(&mut self, expr: &mut TypedExpr) {
        if expr.diverges() {
            return;
        }
        if effect_free(expr) {
            self.forget(expr);
            expr.kind = ExprKind::Atom("nil".to_owned());
            expr.ty = Type::ATOM;
            return;
        }
        match &mut expr.kind {
            ExprKind::Block(items) => {
                if let Some(last) = items.last_mut() {
                    self.discard(last);
                }
            }
            ExprKind::Case { clauses, .. } => {
                for clause in clauses {
                    self.discard(&mut clause.body);
                }
            }
            ExprKind::Cond(clauses) => {
                for (_, body) in clauses {
                    self.discard(body);
                }
            }
            ExprKind::Discard(_) => {}
            kind => {
                let value = std::mem::replace(kind, ExprKind::Unreachable);
                let value = TypedExpr {
                    id: expr.id.clone(),
                    span: expr.span.clone(),
                    ty: expr.ty,
                    kind: value,
                };
                expr.kind = ExprKind::Discard(Box::new(value));
            }
        }
        expr.ty = Type::ATOM;
    }

    /// Takes back the reads of an expression that goes.
    fn forget(&mut self, expr: &TypedExpr) {
        expr.walk(&mut |expr| {
            if let ExprKind::Variable(binding) = expr.kind
                && let Some(reads) = self.reads.get_mut(&binding)
            {
                *reads -= 1;
            }
        });
    }
}

/// The variable of a plain assignment that always matches, and what follows.
fn assigned(expr: &TypedExpr) -> Option<(u32, &TypedExpr)> {
    let ExprKind::Case {
        subjects,
        clauses,
        exhaustive: true,
        failure: MatchFailure::Assignment(_),
        ..
    } = &expr.kind
    else {
        return None;
    };
    let ([_], [clause]) = (subjects.as_slice(), clauses.as_slice()) else {
        return None;
    };
    let CaseClause {
        checks,
        bindings,
        guards,
        body,
    } = clause;
    let [(binding, value)] = bindings.as_slice() else {
        return None;
    };
    let whole =
        matches!(&value.kind, ExprKind::CaseValue { subject: 0, steps } if steps.is_empty());
    (whole && checks.is_empty() && guards.is_empty()).then_some((*binding, body))
}

#[cfg(test)]
mod tests;
