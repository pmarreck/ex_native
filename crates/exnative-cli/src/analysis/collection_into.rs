use super::{Analyzer, Diagnostic, ExprKind, FunctionId, Shape, Span, Type, TypedExpr};

impl Analyzer<'_> {
    pub(super) fn lower_collection_into(
        &mut self,
        label: &str,
        args: std::vec::IntoIter<TypedExpr>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let name = if label.starts_with("Enum.") {
            let source = args.as_slice()[0].ty;
            if self.shapes.function_arity(source) == Some(2)
                || matches!(self.shapes.get(source), Some(Shape::Struct { module, .. }) if module != "Elixir.Range")
            {
                "enum_into_protocol"
            } else {
                "enum_into"
            }
        } else {
            "into"
        };
        let source = FunctionId::new("ExNative.Native.CollectionInto", name, args.len());
        // Collecting no pairs leaves every field of a plain map intact.
        // Keep the call so both operands run once, in source order.
        if name == "enum_into"
            && let [pairs, seed] = args.as_slice()
            && self.shapes.is_empty_list(pairs.ty)
            && matches!(self.shapes.get(seed.ty), Some(Shape::Map(_, Some(fields))) if !fields.contains_key("__struct__"))
        {
            let result = seed.ty;
            let id = format!("{}.into", pairs.id);
            let (ty, kind) = self.lower_call(source, None, args.collect(), span)?;
            if self.shapes.same_repr(result, ty) && result.canonical_key() != ty.canonical_key() {
                let call = TypedExpr {
                    id,
                    span: span.clone(),
                    ty,
                    kind,
                };
                return Ok((result, ExprKind::Block(vec![call])));
            }
            return Ok((ty, kind));
        }
        self.lower_call(source, None, args.collect(), span)
    }
}
