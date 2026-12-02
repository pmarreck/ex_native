use super::pattern::{CaseClause, MatchCheck, MatchFailure, MatchStep};
use super::{Analyzer, ExprKind, Type, TypedExpr};
use crate::diagnostic::{Diagnostic, Span};
use crate::shapes::Shape;

impl Analyzer<'_> {
    pub(super) fn tuple_from_list(
        &mut self,
        list: TypedExpr,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let list = match list {
            TypedExpr {
                kind: ExprKind::List { items, tail: None },
                ..
            } => {
                let tuple = self
                    .shapes
                    .tuple(items.iter().map(|item| item.ty).collect());
                return Ok((tuple, ExprKind::Tuple(items)));
            }
            list => list,
        };
        let length = match self.shapes.get(list.ty) {
            Some(Shape::List(None)) => 0,
            Some(Shape::ListPrefix { facts, .. }) if facts.rest.is_none() => facts.head.len(),
            _ => {
                return Err(self.reject(
                    "EXN-TYPE-UNRESOLVED",
                    "native List.to_tuple/1 requires a list with a known length",
                    &list.span,
                ));
            }
        };
        self.tuple_from_list_width(list, length, span)
    }

    pub(super) fn tuple_from_list_width(
        &mut self,
        list: TypedExpr,
        length: usize,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        if let Some(Shape::Union(members)) = self.shapes.get(list.ty).cloned() {
            let mut clauses = Vec::new();
            for (member, ty) in members.into_iter().enumerate() {
                if length > 0 && self.shapes.list_element(ty) == Some(None) {
                    continue;
                }
                let project = |ty, steps| TypedExpr {
                    id: format!("{}.tuple.{member}", list.id),
                    span: list.span.clone(),
                    ty,
                    kind: ExprKind::CaseValue { subject: 0, steps },
                };
                let (ty, kind) = self.tuple_from_list_width(
                    project(ty, vec![MatchStep::Variant(member)]),
                    length,
                    span,
                )?;
                clauses.push(CaseClause {
                    checks: vec![MatchCheck::Variant {
                        value: project(list.ty, Vec::new()),
                        member,
                        id: member,
                    }],
                    bindings: Vec::new(),
                    guards: Vec::new(),
                    body: TypedExpr {
                        ty,
                        kind,
                        ..project(ty, Vec::new())
                    },
                });
            }
            return Ok(self.case_expression(vec![list], clauses, false, MatchFailure::Unreachable));
        }
        let element = self.shapes.list_element(list.ty).flatten();
        if length > 0 && element.is_none() {
            return Err(self.reject(
                "EXN-TYPE",
                "tuple conversion requires typed list items",
                &list.span,
            ));
        }
        let reference = |label, ty, steps| TypedExpr {
            id: format!("{}.to-tuple.{label}", list.id),
            span: span.clone(),
            ty,
            kind: ExprKind::CaseValue { subject: 0, steps },
        };
        let checks = if self.shapes.list_element(list.ty) == Some(None) {
            Vec::new()
        } else {
            vec![MatchCheck::ListPrefix {
                value: reference("list".to_owned(), list.ty, Vec::new()),
                id: 0,
                len: length,
                exact: true,
            }]
        };
        let items = (0..length)
            .map(|index| {
                reference(
                    index.to_string(),
                    element.expect("a nonempty list has an element layout"),
                    vec![MatchStep::ListItem { prefix: 0, index }],
                )
            })
            .collect::<Vec<_>>();
        let body = TypedExpr {
            id: format!("{}.to-tuple", list.id),
            span: span.clone(),
            ty: self
                .shapes
                .tuple(items.iter().map(|item| item.ty).collect()),
            kind: ExprKind::Tuple(items),
        };
        let clause = CaseClause {
            checks,
            bindings: Vec::new(),
            guards: Vec::new(),
            body,
        };
        Ok(self.case_expression(vec![list], vec![clause], true, MatchFailure::Unreachable))
    }
}
