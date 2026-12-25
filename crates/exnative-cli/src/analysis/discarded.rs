//! Leaves out values that nothing takes: the result of the entry function,
//! and those of the statements before the last one of a block.
//!
//! The branches of such an expression no longer have to agree on a type
//! that holds each of their results. The code still runs, in the same order,
//! and an error leaves it as before. The analysis reports the types without
//! this, so it is a step of its own before the program is written.

use super::{ExprKind, FunctionId, Program, Type, TypedExpr};

impl Program {
    /// Visits every expression once, and a result again when it is
    /// discarded: O(expressions x nesting of blocks).
    pub(crate) fn leave_out_unused_values(&mut self) {
        let bodies = self.functions.iter_mut();
        leave_out_of(
            bodies.map(|(id, function)| (id, &mut function.body)),
            &self.entry,
        );
    }
}

fn leave_out_of<'a>(
    bodies: impl Iterator<Item = (&'a FunctionId, &'a mut TypedExpr)>,
    entry: &FunctionId,
) {
    let mut entry_is_called = false;
    let mut result = None;
    for (id, body) in bodies {
        statements(body);
        body.walk(&mut |expr| {
            entry_is_called |= matches!(
                &expr.kind,
                ExprKind::Call(target, _) | ExprKind::TailCall { target, .. } if target == entry
            );
        });
        if id == entry {
            result = Some(body);
        }
    }
    // A call of the entry can take its result, or be the next round of a loop.
    if let Some(body) = result
        && !entry_is_called
    {
        discard(body);
    }
}

/// Discards what the statements inside of an expression leave.
fn statements(expr: &mut TypedExpr) {
    match &mut expr.kind {
        ExprKind::Block(items) => {
            let taken = TypedExpr::block_tail(items);
            for (index, item) in items.iter_mut().enumerate() {
                statements(item);
                if taken.is_some_and(|taken| index < taken) {
                    discard(item);
                }
            }
        }
        ExprKind::Case { clauses, .. } => {
            for clause in clauses {
                statements(&mut clause.body);
            }
        }
        ExprKind::Cond(clauses) => {
            for (_, body) in clauses {
                statements(body);
            }
        }
        ExprKind::ActorReceive { matcher, after, .. } => {
            statements(matcher);
            if let Some((_, body)) = after {
                statements(body);
            }
        }
        ExprKind::ActorWait { after, .. } | ExprKind::NativeWait { after, .. } => statements(after),
        ExprKind::ActorSpawn { body, .. } => statements(body),
        _ => {}
    }
}

/// Makes the expression an atom, whatever its value was.
fn discard(expr: &mut TypedExpr) {
    if expr.diverges() {
        return;
    }
    match &mut expr.kind {
        ExprKind::Block(items) => {
            if let Some(last) = items.last_mut() {
                discard(last);
            }
        }
        ExprKind::Case { clauses, .. } => {
            for clause in clauses {
                discard(&mut clause.body);
            }
        }
        ExprKind::Cond(clauses) => {
            for (_, body) in clauses {
                discard(body);
            }
        }
        ExprKind::Atom(_) | ExprKind::Variable(_) | ExprKind::Discard(_) => {
            expr.kind = ExprKind::Atom("nil".to_owned());
        }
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

#[cfg(test)]
mod tests;
