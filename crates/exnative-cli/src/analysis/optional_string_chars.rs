use super::{Analyzer, Diagnostic, ExprKind, FunctionId, Shape, StringCharsMode, Type, TypedExpr};

impl Analyzer<'_> {
    pub(super) fn optional_string_chars(
        &mut self,
        value: TypedExpr,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        match self.shapes.get(value.ty) {
            Some(Shape::Union(members)) => {
                return self.string_chars_variants(
                    value,
                    members.clone(),
                    StringCharsMode::IfDefined,
                );
            }
            Some(Shape::Struct { module, .. })
                if module.strip_prefix("Elixir.").unwrap_or(module) == "Regex"
                    && !self.definitions.contains_key(&FunctionId::new(
                        "String.Chars.Regex",
                        "to_string",
                        1,
                    )) => {}
            Some(Shape::Map(key_value, fields))
                if key_value.is_some()
                    || fields
                        .as_ref()
                        .is_some_and(|fields| fields.contains_key("__struct__")) =>
            {
                return Err(self.reject(
                    "EXN-PROTOCOL",
                    "optional String.Chars dispatch requires a statically known struct tag",
                    &value.span,
                ));
            }
            Some(Shape::Struct { .. }) => return self.string_chars(value),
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
