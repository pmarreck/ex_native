//! A rescue or catch observes the last completed write at the point
//! of failure. The handler is outside its own protected region.
use super::{Demand, ExprKind, Proof, TypedExpr};

impl Proof<'_> {
    pub(super) fn protected(
        &mut self,
        expr: &TypedExpr,
        mut normal: Demand,
        handlers: &Demand,
    ) -> Option<Demand> {
        match &expr.kind {
            ExprKind::Block(items) => {
                for item in items.iter().rev() {
                    normal = self.protected(item, normal, handlers)?;
                }
            }
            // A direct store commits after its input is evaluated. A
            // literal cannot raise, and the store itself has no error path.
            ExprKind::EnvWrite { cell, value, .. }
                if *cell == self.cell && value.as_deref().is_none_or(literal) =>
            {
                return self.visit(expr, normal);
            }
            _ => {
                // A failure anywhere in a read-only expression sees
                // the same setting. If an effectful call, a controller
                // or a nested writer could fail mid-update, decline to
                // discard any startup value or intermediate assignment.
                normal.add(self.nested_reads(expr)?);
                normal.add(handlers.clone());
            }
        }
        Some(normal)
    }
}

fn literal(value: &TypedExpr) -> bool {
    match &value.kind {
        ExprKind::Atom(_) | ExprKind::Integer(_) => true,
        ExprKind::List { items, tail: None } | ExprKind::Tuple(items) => items.iter().all(literal),
        _ => false,
    }
}
