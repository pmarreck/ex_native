use super::{Analyzer, ExprKind, Type, TypedExpr};
use crate::diagnostic::Diagnostic;
use crate::shapes::{Shape, Shapes};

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

pub struct ImproperCodepointCall {
    pub value: Box<TypedExpr>,
    pub item: Type,
    pub list: Type,
    pub empty: Type,
    pub binary_error: Type,
    pub list_error: Type,
}

pub struct NestedCodepointCall {
    pub value: Box<TypedExpr>,
    pub item: Type,
    pub proper: Type,
    pub improper: Type,
    pub binary_error: Type,
    pub list_error: Type,
}

impl Analyzer<'_> {
    pub(super) fn flat_unicode_codepoint(
        &mut self,
        value: TypedExpr,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        if self
            .shapes
            .alternatives(&value.ty)
            .iter()
            .all(|&member| member == Type::Binary || flat_binary_tail(&self.shapes, member))
        {
            return Ok(self.improper_unicode_codepoint(value));
        }
        let is_flat = self.shapes.list_element(value.ty).is_some_and(|element| {
            element.is_none_or(|element| {
                self.shapes
                    .alternatives(&element)
                    .iter()
                    .all(|member| matches!(member, Type::Binary | Type::Integer))
            })
        });
        if !is_flat && proper_list(&self.shapes, value.ty) {
            return Ok(self.nested_unicode_codepoint(value));
        }
        let Some(item) = self.shapes.list_element(value.ty) else {
            return Err(self.reject(
                "EXN-TYPE",
                "native unicode_util:cp requires a binary or supported typed chardata",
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

    fn improper_unicode_codepoint(&mut self, value: TypedExpr) -> (Type, ExprKind) {
        let item = self.shapes.union([Type::Integer, Type::Binary]);
        let list = self.shapes.improper_list(item, Type::Binary);
        let empty = self.shapes.list(None);
        let binary_error = self
            .shapes
            .tagged_tuple(vec![Type::Atom, Type::Binary], "error");
        let list_error = self.shapes.tagged_tuple(vec![Type::Atom, list], "error");
        self.record_capability("typed-list", "unicode_util.cp/1");
        self.record_capability("flat-unicode-binary-codepoint", "unicode_util.cp/1");
        (
            self.shapes.union([list, empty, binary_error, list_error]),
            ExprKind::ImproperUnicodeCodepoint(ImproperCodepointCall {
                value: Box::new(value),
                item,
                list,
                empty,
                binary_error,
                list_error,
            }),
        )
    }

    fn nested_unicode_codepoint(&mut self, value: TypedExpr) -> (Type, ExprKind) {
        let item = self.shapes.union([Type::Integer, Type::Binary]);
        let proper = self.shapes.recursive_list(item);
        let improper = self.shapes.improper_list(item, Type::Binary);
        let binary_error = self
            .shapes
            .tagged_tuple(vec![Type::Atom, Type::Binary], "error");
        let list_error = self.shapes.tagged_tuple(vec![Type::Atom, proper], "error");
        self.record_capability("typed-list", "unicode_util.cp/1");
        self.record_capability("nested-unicode-codepoint", "unicode_util.cp/1");
        (
            self.shapes
                .union([proper, improper, binary_error, list_error]),
            ExprKind::NestedUnicodeCodepoint(NestedCodepointCall {
                value: Box::new(value),
                item,
                proper,
                improper,
                binary_error,
                list_error,
            }),
        )
    }
}

fn flat_binary_tail(shapes: &Shapes, ty: Type) -> bool {
    let (heads, tail) = shapes.cons_prefix(ty);
    let is_leaf = |value| {
        shapes
            .alternatives(&value)
            .iter()
            .all(|&member| matches!(member, Type::Binary | Type::Integer))
    };
    heads.iter().all(|&head| is_leaf(head))
        && match shapes.get(tail) {
            Some(Shape::ImproperList { item, terminal }) => {
                *terminal == Type::Binary && is_leaf(*item)
            }
            _ => !heads.is_empty() && tail == Type::Binary,
        }
}

fn proper_list(shapes: &Shapes, ty: Type) -> bool {
    shapes.alternatives(&ty).iter().all(|&member| {
        let item = match shapes.get(member) {
            Some(Shape::RecursiveList(item)) => Some(Some(*item)),
            _ => shapes.list_element(member),
        };
        item.is_some_and(|item| {
            item.is_none_or(|item| {
                shapes.alternatives(&item).iter().all(|&member| {
                    matches!(member, Type::Integer | Type::Binary) || proper_list(shapes, member)
                })
            })
        })
    })
}
