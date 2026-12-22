//! A structural list traversal may rebuild each element unchanged.
//! Keep the caller's ordering for its result. The call and its effects
//! are still analyzed before applying this return-value rule.
use super::{ExprKind, FunctionId, MatchCheck, MatchStep, Trace, TypedExpr};
use crate::analysis::CaseClause;

fn projected<'a>(clause: &'a CaseClause, expr: &TypedExpr) -> Option<&'a [MatchStep]> {
    let ExprKind::Variable(version) = &expr.kind else {
        return None;
    };
    let (_, source) = clause.bindings.iter().find(|(v, _)| v == version)?;
    match &source.kind {
        ExprKind::CaseValue { subject: 0, steps } => Some(steps),
        _ => None,
    }
}

fn prefix(clause: &CaseClause, len: usize) -> Option<usize> {
    let [
        MatchCheck::ListPrefix {
            value,
            id,
            len: width,
            exact,
        },
    ] = clause.checks.as_slice()
    else {
        return None;
    };
    (*width == len
        && *exact == (len == 0)
        && clause.guards.is_empty()
        && matches!(&value.kind, ExprKind::CaseValue { subject: 0, steps } if steps.is_empty()))
    .then_some(*id)
}

impl Trace<'_, '_> {
    pub(super) fn rebuilds_list(&self, id: &FunctionId) -> bool {
        let Some(function) = self.functions.get(id) else {
            return false;
        };
        let [(version, ty)] = function.params.as_slice() else {
            return false;
        };
        let ExprKind::Case {
            subjects, clauses, ..
        } = &function.body.kind
        else {
            return false;
        };
        if !matches!(subjects.as_slice(), [arg] if matches!(arg.kind, ExprKind::Variable(v) if v == *version))
        {
            return false;
        }
        let [base, step] = clauses.as_slice() else {
            return false;
        };
        if prefix(base, 0).is_none()
            || !matches!(&base.body.kind, ExprKind::List {items,tail:None} if items.is_empty())
        {
            return false;
        }
        let Some(slot) = prefix(step, 1) else {
            return false;
        };
        let ExprKind::List {
            items,
            tail: Some(tail),
        } = &step.body.kind
        else {
            return false;
        };
        let [head] = items.as_slice() else {
            return false;
        };
        let ExprKind::Call(next, inputs) = &tail.kind else {
            return false;
        };
        if next != id
            || !matches!(inputs.as_slice(), [arg] if matches!(projected(step,arg),Some([MatchStep::ListTail{prefix}]) if *prefix == slot))
        {
            return false;
        }
        match &head.kind {
            ExprKind::Variable(_) => matches!(projected(step,head),Some([MatchStep::ListItem {prefix,index:0}]) if *prefix == slot),
            // Reconstructing a prefix of a wider tuple, swapping fields,
            // or changing the key does not preserve the original list.
            ExprKind::Tuple(fields) => self.shapes.list_element(*ty).flatten().is_some_and(|element| {
                matches!(self.shapes.get(element),Some(crate::shapes::Shape::Tuple(parts)) if parts.len()==fields.len())
                && fields.iter().enumerate().all(|(i,field)|matches!(projected(step,field),
                    Some([MatchStep::ListItem {prefix,index:0}, MatchStep::Field(index)]) if *prefix == slot && *index == i))
            }),
            _ => false,
        }
    }
}
