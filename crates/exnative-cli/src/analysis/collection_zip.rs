use super::{Analyzer, ExprKind, FunctionId, Type, TypedExpr};
use crate::diagnostic::{Diagnostic, Span};
use crate::shapes::Shape;

impl Analyzer<'_> {
    pub(super) fn zip_tuple_group(
        &mut self,
        eager: bool,
        sources: TypedExpr,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let width = match (&sources.kind, self.shapes.get(sources.ty)) {
            (ExprKind::List { items, tail: None }, _) => items.len(),
            (_, Some(Shape::List(None))) => 0,
            (_, Some(Shape::ListPrefix { facts, .. })) if facts.rest.is_none() => facts.head.len(),
            _ => {
                return Err(self.reject(
                    "EXN-TYPE-UNRESOLVED",
                    "tuple-returning grouped zip requires a known number of sources",
                    &sources.span,
                ));
            }
        };
        let convert = FunctionId::new("exnative_bif", &format!("tuple_width_{width}"), 1);
        let mapper = TypedExpr {
            id: format!("{}.zip_row", sources.id),
            span: sources.span.clone(),
            ty: self.shapes.function(convert, true),
            kind: ExprKind::FunctionRef,
        };
        let name = if eager { "enum_zip_with" } else { "zip_with" };
        let helper = FunctionId::new("ExNative.Native.StreamZipGroup", name, 2);
        self.lower_call(helper, None, vec![sources, mapper], span)
    }
}

impl Analyzer<'_> {
    // Preserve the outer width before normalizing tuple inputs. Grouped
    // zip then uses the same row construction and shortest-source stop
    // as Enum.zip/1, without requiring the width of any individual list.
    pub(super) fn list_zip(
        &mut self,
        sources: TypedExpr,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let ExprKind::List { items, tail: None } = sources.kind else {
            if self.shapes.list_element(sources.ty) == Some(None) {
                return self.zip_tuple_group(true, sources, span);
            }
            return Err(self.reject(
                "EXN-TYPE-UNRESOLVED",
                "tuple-returning grouped zip requires a known number of sources",
                &sources.span,
            ));
        };
        let normalized = items
            .into_iter()
            .map(|source| self.zip_list_source(source))
            .collect::<Result<Vec<_>, _>>()?;
        let (ty, kind) = self.list_literal(normalized, None)?;
        self.zip_tuple_group(
            true,
            TypedExpr {
                ty,
                kind,
                ..sources
            },
            span,
        )
    }

    fn zip_list_source(&mut self, source: TypedExpr) -> Result<TypedExpr, Diagnostic> {
        use super::pattern::{CaseClause, MatchFailure, MatchStep};
        if self.shapes.is_list_domain(source.ty) {
            return Ok(source);
        }
        let Some(Shape::Tuple(fields)) = self.shapes.get(source.ty) else {
            return Err(self.reject(
                "EXN-TYPE",
                "List.zip/1 expects lists or tuples",
                &source.span,
            ));
        };
        // Evaluate the input tuple once, even for an empty tuple or a
        // function call. Build list items by projection in field order.
        let items = fields
            .iter()
            .enumerate()
            .map(|(i, &ty)| TypedExpr {
                id: format!("{}.field.{i}", source.id),
                span: source.span.clone(),
                ty,
                kind: ExprKind::CaseValue {
                    subject: 0,
                    steps: vec![MatchStep::Field(i)],
                },
            })
            .collect();
        let (ty, kind) = self.list_literal(items, None)?;
        let id = source.id.clone();
        let span = source.span.clone();
        let clause = CaseClause {
            checks: vec![],
            bindings: vec![],
            guards: vec![],
            body: TypedExpr {
                id: format!("{id}.list"),
                span: span.clone(),
                ty,
                kind,
            },
        };
        let (ty, kind) =
            self.case_expression(vec![source], vec![clause], true, MatchFailure::Unreachable);
        Ok(TypedExpr { id, span, ty, kind })
    }
}
