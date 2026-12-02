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
