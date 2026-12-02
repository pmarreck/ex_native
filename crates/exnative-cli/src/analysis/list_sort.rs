use super::pattern::{CaseClause, MatchFailure};
use super::{Analyzer, ExprKind, Type, TypedExpr};
use crate::diagnostic::{Diagnostic, Span};
use crate::shapes::Shape;

impl Analyzer<'_> {
    pub(super) fn sort_first_integer_key(
        &mut self,
        args: Vec<TypedExpr>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let project = |subject: usize| TypedExpr {
            id: format!("{}.keysort.{subject}", args[subject].id),
            span: args[subject].span.clone(),
            ty: args[subject].ty,
            kind: ExprKind::CaseValue {
                subject,
                steps: Vec::new(),
            },
        };
        let list = project(0);
        let id = format!("{}.keysort", args[0].id);
        // The tuple layout proves that every entry has an integer first key.
        // Other layouts keep the source sort's term order and error behavior.
        let (ty, kind) = match self
            .shapes
            .list_element(list.ty)
            .flatten()
            .and_then(|element| self.shapes.get(element))
        {
            Some(Shape::Tuple(fields)) if fields.first() == Some(&Type::Integer) => {
                (list.ty, ExprKind::ListIntegerKeySort(Box::new(list)))
            }
            _ => self.invoke_values(&id, span, project(1), vec![list])?,
        };
        let clause = CaseClause {
            checks: Vec::new(),
            bindings: Vec::new(),
            guards: Vec::new(),
            body: TypedExpr {
                id,
                span: span.clone(),
                ty,
                kind,
            },
        };
        Ok(self.case_expression(args, vec![clause], true, MatchFailure::Unreachable))
    }
}
