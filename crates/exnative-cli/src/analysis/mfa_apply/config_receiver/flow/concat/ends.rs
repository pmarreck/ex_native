//! Keep literal endpoints of an append when a runtime operand prevents
//! construction of a complete row layout. Arguments have already run.
use super::super::super::paths::Prefix;
use super::forward::Operand;
use super::{ExprKind, Sources, Trace, TypedExpr};

impl<'a> Trace<'a, '_> {
    pub(in super::super) fn appended_ends(&self, expr: &'a TypedExpr) -> Option<Prefix> {
        let caller = |value| self.literal(value).unwrap_or(value);
        let (left, right) = if let Some((left, right)) = self.append_operands(expr) {
            (Some(caller(left)), Some(caller(right)))
        } else {
            let ExprKind::Call(id, inputs) = &expr.kind else {
                return None;
            };
            let chain = self.append_chain(id)?;
            let resolve = |operand| match chain.resolve(operand)? {
                Operand::Argument(slot) => inputs.get(slot).map(caller),
                Operand::Local(value) => Some(value),
            };
            (resolve(chain.left), chain.right.and_then(resolve))
        };
        let items = self.literal_end([right, left], false);
        let trailing = self.literal_end([left, right], true);
        (!items.is_empty() || !trailing.is_empty()).then_some(Prefix {
            items,
            trailing,
            rest: None,
        })
    }

    // Visit fragments in order from the requested end. Each literal item
    // occupies one slot, even when its value is unknown. A runtime list
    // has unknown width and prevents indexing anything beyond it.
    fn literal_end(&self, operands: [Option<&'a TypedExpr>; 2], back: bool) -> Vec<Sources> {
        let mut pending = Vec::from(operands);
        let mut result = Vec::new();
        let limit = self.paths.max_list.max(1);
        while let Some(Some(operand)) = pending.pop() {
            if let Some((left, right)) = self.append_operands(operand) {
                let (first, second) = if back { (right, left) } else { (left, right) };
                pending.extend([Some(second), Some(first)]);
                continue;
            }
            let ExprKind::List { items, tail } = &operand.kind else {
                break;
            };
            if back && tail.is_some() {
                break;
            }
            for index in 0..items.len() {
                let item = &items[if back { items.len() - 1 - index } else { index }];
                let choices = match &item.kind {
                    ExprKind::Atom(name) => Sources::from([self.stored_atom(item, name.clone())]),
                    _ => Sources::new(),
                };
                result.push(choices);
                if result.len() == limit {
                    break;
                }
            }
            if result.len() == limit || tail.is_some() {
                break;
            }
        }
        // A wholly unknown run supplies no additional receiver evidence.
        while result.last().is_some_and(Sources::is_empty) {
            result.pop();
        }
        result
    }
}
