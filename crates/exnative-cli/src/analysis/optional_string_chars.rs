use super::{
    Analyzer, Diagnostic, ExprKind, FunctionId, Shape, Type, TypedExpr, characters::CharsMode,
};

impl Analyzer<'_> {
    pub(super) fn optional_string_chars(
        &mut self,
        value: TypedExpr,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        match self.shapes.get(value.ty) {
            Some(Shape::Union(members)) => {
                return self.chars_variants(value, members.clone(), CharsMode::IfDefined);
            }
            Some(Shape::Struct { module, .. }) => {
                // Missing implementations are ordinary omitted fields. A
                // known implementation that failed to link is still an error.
                let name = module.strip_prefix("Elixir.").unwrap_or(module);
                let implementation = format!("String.Chars.{name}");
                if self
                    .definitions
                    .contains_key(&FunctionId::new(&implementation, "to_string", 1))
                    || self
                        .project
                        .available_modules
                        .contains(&format!("Elixir.{implementation}"))
                {
                    return self.string_chars(value);
                }
            }
            // Like a comprehension, distinguish a plain map from a
            // possible struct before dropping its protocol callback.
            Some(Shape::Map(..)) if !self.source_is_plain_map(&value) => {
                return Err(self.reject(
                    "EXN-PROTOCOL",
                    "optional String.Chars dispatch requires a statically known struct tag",
                    &value.span,
                ));
            }
            _ if matches!(
                value.ty,
                Type::Atom(_) | Type::Integer | Type::Float | Type::Binary | Type::Bitstring
            ) || self.shapes.is_list_domain(value.ty) =>
            {
                return self.string_chars(value);
            }
            _ => {}
        }

        let nil = TypedExpr {
            id: format!("{}.no_string_chars", value.id),
            span: value.span.clone(),
            ty: self.shapes.atom("nil"),
            kind: ExprKind::Atom("nil".into()),
        };
        Ok((Type::ATOM, ExprKind::Block(vec![value, nil])))
    }
}
