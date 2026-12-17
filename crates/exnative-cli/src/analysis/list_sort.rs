use super::pattern::{CaseClause, MatchFailure};
use super::{Analyzer, ExprKind, FunctionId, Type, TypedExpr};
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
            Some(Shape::Tuple(fields)) if fields.first().is_some_and(|ty| ty.is_integer()) => {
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

    pub(super) fn list_keysort(
        &mut self,
        mut args: Vec<TypedExpr>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let sorter = &args[2];
        if let ExprKind::Tuple(fields) = &sorter.kind
            && let [direction, module] = fields.as_slice()
            && let ExprKind::Atom(direction) = &direction.kind
            && matches!(module.kind, ExprKind::Atom(_))
            && let Some(after) = match direction.as_str() {
                "asc" => Some("gt"),
                "desc" => Some("lt"),
                _ => None,
            }
        {
            let sorter = args.pop().expect("resolved List.keysort sorter");
            let ExprKind::Tuple(mut fields) = sorter.kind else {
                unreachable!("validated literal module sorter");
            };
            let module = fields.pop().expect("module sorter has two fields");
            let tag = TypedExpr {
                id: format!("{}.keysort.direction", sorter.id),
                span: sorter.span.clone(),
                ty: self.shapes.atom(after),
                kind: ExprKind::Atom(after.to_owned()),
            };
            args.extend([module, tag]);
            let direct = FunctionId::new("List", "keysort_by_module", 4);
            return self.lower_call(direct, None, args, span);
        }
        let fallback = FunctionId::new("List", "keysort", 3);
        self.lower_call(fallback, None, args, span)
    }
}
