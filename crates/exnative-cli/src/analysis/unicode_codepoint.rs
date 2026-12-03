use super::{Analyzer, ExprKind, Type, TypedExpr};
use crate::diagnostic::Diagnostic;

pub struct FlatCodepointCall {
    pub value: Box<TypedExpr>,
    pub item: Type,
    pub binary: Option<FlatBinaryCodepoint>,
}

pub struct FlatBinaryCodepoint {
    pub element: Type,
    pub proper: Type,
    pub found: Type,
    pub binary_error: Type,
    pub list_error: Type,
}

impl Analyzer<'_> {
    pub(super) fn flat_unicode_codepoint(
        &mut self,
        value: TypedExpr,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let Some(item) = self.shapes.list_element(value.ty) else {
            return Err(self.reject(
                "EXN-TYPE",
                "native unicode_util:cp requires a binary or typed flat chardata list",
                &value.span,
            ));
        };
        let Some(item) = item else {
            return Ok((value.ty, value.kind));
        };
        if !self
            .shapes
            .alternatives(&item)
            .iter()
            .all(|&member| matches!(member, Type::Binary | Type::Integer))
        {
            return Err(self.reject(
                "EXN-TYPE",
                "native unicode_util:cp requires integer or binary list elements",
                &value.span,
            ));
        }
        self.record_capability("typed-list", "unicode_util.cp/1");
        self.record_capability("flat-unicode-codepoint", "unicode_util.cp/1");
        let binary = if item == Type::Integer {
            None
        } else {
            self.record_capability("flat-unicode-binary-codepoint", "unicode_util.cp/1");
            let element = self.shapes.union([Type::Integer, Type::Binary]);
            let proper = self.shapes.list(Some(element));
            let found = self.shapes.improper_cons(Type::Integer, Type::Binary);
            let binary_error = self
                .shapes
                .tagged_tuple(vec![Type::Atom, Type::Binary], "error");
            let input_list = self.shapes.list(Some(item));
            let list_error = self
                .shapes
                .tagged_tuple(vec![Type::Atom, input_list], "error");
            Some(FlatBinaryCodepoint {
                element,
                proper,
                found,
                binary_error,
                list_error,
            })
        };
        let result = binary.as_ref().map_or(value.ty, |layout| {
            self.shapes.union([
                layout.proper,
                layout.found,
                layout.binary_error,
                layout.list_error,
            ])
        });
        Ok((
            result,
            ExprKind::FlatUnicodeCodepoint(FlatCodepointCall {
                value: Box::new(value),
                item,
                binary,
            }),
        ))
    }
}
