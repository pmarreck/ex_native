//! Character conversion protocols dispatch on the first argument's type.
//! For a union, evaluate the argument once before selecting its callback.
use super::{
    Adapter, Analyzer, CaseClause, Diagnostic, ExprKind, FunctionId, MatchCheck, MatchFailure,
    MatchStep, Shape, Type, TypedExpr,
};
use crate::analysis::Capability;

pub(super) enum CharsMode {
    Required,
    IfDefined,
    Charlist,
}

impl Analyzer<'_> {
    pub(super) fn list_chars(&mut self, value: TypedExpr) -> Result<(Type, ExprKind), Diagnostic> {
        let span = value.span.clone();
        match self.shapes.get(value.ty) {
            Some(Shape::Struct { module, .. }) => {
                let module = module.strip_prefix("Elixir.").unwrap_or(module);
                let implementation =
                    FunctionId::new(&format!("List.Chars.{module}"), "to_charlist", 1);
                if !self.definitions.contains_key(&implementation) {
                    return Err(self.reject(
                        "EXN-PROTOCOL",
                        format!("no native List.Chars implementation for {module}"),
                        &span,
                    ));
                }
                let adapter = self.resolve_call(&implementation, true, &span)?;
                return self.lower_call(implementation, adapter, vec![value], &span);
            }
            Some(Shape::Union(members)) => {
                return self.chars_variants(value, members.clone(), CharsMode::Charlist);
            }
            _ => {}
        }
        // List.Chars.List passes through even improper lists. In contrast
        // List.to_charlist/1 interprets its argument as Unicode chardata.
        if self.shapes.is_elixir_list(value.ty) {
            return Ok((value.ty, value.kind));
        }
        let text = if value.ty.is_binary() {
            value
        } else if matches!(value.ty, Type::Atom(_) | Type::Integer | Type::Float) {
            let id = format!("{}.list_chars.text", value.id);
            let (ty, kind) = self.string_chars(value)?;
            TypedExpr {
                id,
                span: span.clone(),
                ty,
                kind,
            }
        } else {
            return Err(self.reject(
                "EXN-PROTOCOL",
                "no native List.Chars implementation for this value",
                &span,
            ));
        };
        self.lower_adapter(Adapter::StringToCharlist, vec![text], &span)
    }

    pub(super) fn string_chars(
        &mut self,
        value: TypedExpr,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        match self.shapes.get(value.ty) {
            Some(Shape::Struct { module, .. }) => {
                let module = module.strip_prefix("Elixir.").unwrap_or(module);
                let implementation =
                    FunctionId::new(&format!("String.Chars.{module}"), "to_string", 1);
                let span = value.span.clone();
                if !self.definitions.contains_key(&implementation) {
                    if module == "Regex" {
                        return self.string_chars_protocol_error(value);
                    }
                    return Err(self.reject(
                        "EXN-PROTOCOL",
                        format!("no native String.Chars implementation for {module}"),
                        &span,
                    ));
                }
                let adapter = self.resolve_call(&implementation, true, &span)?;
                let (ty, kind) = self.lower_call(implementation, adapter, vec![value], &span)?;
                if !ty.is_binary() {
                    return Err(self.reject(
                        "EXN-PROTOCOL",
                        "String.Chars.to_string/1 must return a binary for native interpolation",
                        &span,
                    ));
                }
                return Ok((ty, kind));
            }
            Some(Shape::Union(members))
                if members.iter().any(|ty| {
                    matches!(self.shapes.get(*ty), Some(Shape::Struct { .. }))
                        || !self.is_builtin_string_chars(*ty)
                }) && members.iter().any(|ty| self.can_string_chars(*ty)) =>
            {
                return self.chars_variants(value, members.clone(), CharsMode::Required);
            }
            _ => {}
        }
        if value.ty.is_binary() {
            return Ok((value.ty, value.kind));
        }
        let adapter = Adapter::StringChars.name();
        for ty in self.shapes.alternatives(&value.ty).to_vec() {
            match ty {
                Type::Binary | Type::Atom(_) => {}
                Type::Integer => self.record_capability(Capability::INTEGER_FORMATTING, adapter),
                Type::Float => self.record_capability(Capability::FLOAT_FORMATTING, adapter),
                ty if self.shapes.is_list_domain(ty) && self.shapes.is_chardata(ty) => {
                    self.record_capability(Capability::UTF8_CHARDATA, adapter);
                }
                _ => {
                    return Err(self.reject(
                        "EXN-TYPE",
                        "native interpolation requires binary, atom, integer, float, or chardata list layouts",
                        &value.span,
                    ));
                }
            }
        }
        Ok((Type::Binary, ExprKind::StringChars(Box::new(value))))
    }

    pub(super) fn chars_variants(
        &mut self,
        value: TypedExpr,
        members: Vec<Type>,
        mode: CharsMode,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let mut clauses = Vec::with_capacity(members.len());
        for (member, ty) in members.into_iter().enumerate() {
            let projected = |ty, steps, suffix| TypedExpr {
                id: format!("{}.string_chars.{member}.{suffix}", value.id),
                span: value.span.clone(),
                ty,
                kind: ExprKind::CaseValue { subject: 0, steps },
            };
            let input = projected(ty, vec![MatchStep::Variant(member)], "value");
            let (ty, kind) = match mode {
                CharsMode::Required => self.string_chars_member(input)?,
                CharsMode::IfDefined => self.optional_string_chars(input)?,
                CharsMode::Charlist => self.list_chars(input)?,
            };
            clauses.push(CaseClause {
                checks: vec![MatchCheck::Variant {
                    value: projected(value.ty, Vec::new(), "subject"),
                    member,
                    id: member,
                }],
                bindings: Vec::new(),
                guards: Vec::new(),
                body: TypedExpr {
                    id: format!("{}.string_chars.{member}.result", value.id),
                    span: value.span.clone(),
                    ty,
                    kind,
                },
            });
        }
        Ok(self.case_expression(vec![value], clauses, false, MatchFailure::Unreachable))
    }

    fn is_builtin_string_chars(&self, ty: Type) -> bool {
        matches!(
            ty,
            Type::Binary | Type::Atom(_) | Type::Integer | Type::Float
        ) || (self.shapes.is_list_domain(ty) && self.shapes.is_chardata(ty))
    }

    fn can_string_chars(&self, ty: Type) -> bool {
        if self.is_builtin_string_chars(ty) {
            return true;
        }
        if let Some(Shape::Struct { module, .. }) = self.shapes.get(ty) {
            let module = module.strip_prefix("Elixir.").unwrap_or(module);
            let implementation = FunctionId::new(&format!("String.Chars.{module}"), "to_string", 1);
            return module == "Regex" || self.definitions.contains_key(&implementation);
        }
        false
    }

    fn string_chars_member(&mut self, value: TypedExpr) -> Result<(Type, ExprKind), Diagnostic> {
        if self.can_string_chars(value.ty)
            || matches!(self.shapes.get(value.ty), Some(Shape::Struct { .. }))
        {
            self.string_chars(value)
        } else {
            self.string_chars_protocol_error(value)
        }
    }
}
