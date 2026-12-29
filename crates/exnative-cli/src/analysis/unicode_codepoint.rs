use super::unicode_conversion::{DeepUnicodeLayout, deep_unicode_leaf_types};
use super::{Analyzer, ExprKind, Type, TypedExpr};
use crate::analysis::Capability;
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
    pub improper_error: Option<Type>,
    pub deep: Option<DeepUnicodeLayout>,
}

pub struct NestedGraphemeCall {
    pub value: Box<TypedExpr>,
    pub leaf: Type,
    pub charlist: Type,
    pub cluster: Type,
    pub proper: Type,
    pub improper: Type,
    pub binary_error: Type,
    pub list_error: Type,
    pub improper_error: Option<Type>,
    pub deep: Option<DeepUnicodeLayout>,
}

pub struct GraphemeLengthCall {
    pub value: Box<TypedExpr>,
    pub leaf: Type,
    pub proper: Type,
    pub remainder: Type,
    pub error: Type,
    pub deep: Option<DeepUnicodeLayout>,
}

impl Analyzer<'_> {
    pub(super) fn erlang_string_length(
        &mut self,
        value: TypedExpr,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        self.require_bounded_remainder(&value)?;
        if !chardata_value(&self.shapes, value.ty) {
            return Err(self.reject(
                "EXN-TYPE",
                "native string:length requires a binary or supported typed chardata",
                &value.span,
            ));
        }
        let leaf = self.shapes.union([Type::Integer, Type::Binary]);
        let depth = self.shapes.unicode_improper_depth(value.ty).0;
        let deep = (depth != 0).then(|| self.grapheme_chardata_layout(depth, "string.length/1"));
        let (proper, improper) = match &deep {
            Some(layout) => {
                let outer = layout.levels.last().expect("deep grapheme remainder");
                (outer.proper, outer.improper.map(|(ty, _)| ty))
            }
            None => (self.shapes.recursive_list(leaf), None),
        };
        let remainder = self
            .shapes
            .union([Type::Binary, proper].into_iter().chain(improper));
        let error = self
            .shapes
            .tagged_tuple(vec![Type::ATOM, remainder], "badarg");
        self.record_capability(Capability::TYPED_LIST, "string.length/1");
        self.record_capability(Capability::NESTED_UNICODE_GRAPHEME, "string.length/1");
        Ok((
            Type::Integer,
            ExprKind::ErlangStringLength(GraphemeLengthCall {
                value: Box::new(value),
                leaf,
                proper,
                remainder,
                error,
                deep,
            }),
        ))
    }

    pub(super) fn nested_unicode_grapheme(
        &mut self,
        value: TypedExpr,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        self.require_bounded_remainder(&value)?;
        let depth = self.shapes.unicode_improper_depth(value.ty).0;
        let binary = self
            .shapes
            .alternatives(&value.ty)
            .iter()
            .any(|ty| ty.is_binary());
        let mut leaves = vec![Type::Integer, Type::Binary];
        // The deep walker keeps invalid leaf terms in its layout's scalar and
        // terminal, so a remainder fed back into gc, as :string.slice/2,3 does,
        // retains them exactly. Its lookahead also reproduces BEAM's remainder
        // shapes, such as [97, 98 | :invalid] for [[?a], ?b, :invalid], so every
        // input with invalid leaves takes it; pure chardata lists keep the nested
        // walker.
        let (supported, deep_input) = if depth != 0 || binary {
            (
                deep_unicode_leaf_types(&self.shapes, value.ty, &mut leaves),
                true,
            )
        } else if chardata_value(&self.shapes, value.ty) {
            (true, false)
        } else {
            let supported = self.shapes.is_elixir_list(value.ty)
                && deep_unicode_leaf_types(&self.shapes, value.ty, &mut leaves);
            (supported, supported)
        };
        if !supported {
            return Err(self.reject(
                "EXN-TYPE",
                "native unicode_util:gc requires a binary or supported typed chardata",
                &value.span,
            ));
        }
        let leaf = self.shapes.union(leaves.iter().copied());
        let terminal = self
            .shapes
            .union(leaves.iter().copied().filter(|&leaf| !leaf.is_integer()));
        let charlist = self.shapes.list(Some(Type::Integer));
        let cluster = self.shapes.union([Type::Integer, charlist]);
        let deep = deep_input.then(|| {
            self.record_capability(Capability::IMPROPER_UNICODE_GRAPHEME, "unicode_util.gc/1");
            self.deep_unicode_layout_with(depth.max(1), leaf, terminal)
        });
        let (proper, improper) = match &deep {
            Some(layout) => {
                let outer = layout.levels.last().expect("deep grapheme result");
                (
                    outer.proper,
                    outer.improper.expect("deep grapheme result tail").0,
                )
            }
            None => (
                self.shapes.recursive_list(leaf),
                self.shapes.improper_list(cluster, Type::Binary),
            ),
        };
        let binary_error = self
            .shapes
            .tagged_tuple(vec![Type::ATOM, Type::Binary], "error");
        let list_error = self.shapes.tagged_tuple(vec![Type::ATOM, proper], "error");
        let improper_error = deep.as_ref().map(|_| {
            self.shapes
                .tagged_tuple(vec![Type::ATOM, improper], "error")
        });
        self.record_capability(Capability::TYPED_LIST, "unicode_util.gc/1");
        self.record_capability(Capability::NESTED_UNICODE_GRAPHEME, "unicode_util.gc/1");
        Ok((
            self.shapes.union(
                [proper, improper, binary_error, list_error]
                    .into_iter()
                    .chain(improper_error),
            ),
            ExprKind::NestedUnicodeGrapheme(NestedGraphemeCall {
                value: Box::new(value),
                leaf,
                charlist,
                cluster,
                proper,
                improper,
                binary_error,
                list_error,
                improper_error,
                deep,
            }),
        ))
    }

    fn grapheme_chardata_layout(&mut self, depth: usize, caller: &str) -> DeepUnicodeLayout {
        self.record_capability(Capability::IMPROPER_UNICODE_GRAPHEME, caller);
        self.deep_unicode_layout(depth)
    }

    pub(super) fn flat_unicode_codepoint(
        &mut self,
        value: TypedExpr,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        self.require_bounded_remainder(&value)?;
        if self
            .shapes
            .alternatives(&value.ty)
            .iter()
            .all(|&member| member.is_binary() || flat_binary_tail(&self.shapes, member))
        {
            return Ok(self.improper_unicode_codepoint(value));
        }
        let depth = self.shapes.unicode_improper_depth(value.ty).0;
        // A binary joined with a proper list has no improper cons cells in
        // its input, but cp can still return a code point with a binary tail.
        let binary = self
            .shapes
            .alternatives(&value.ty)
            .iter()
            .any(|ty| ty.is_binary());
        if (depth != 0 || binary) && chardata_value(&self.shapes, value.ty) {
            return Ok(self.nested_unicode_codepoint(value, depth.max(1)));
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
            return Ok(self.nested_unicode_codepoint(value, 0));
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
        self.record_capability(Capability::TYPED_LIST, "unicode_util.cp/1");
        self.record_capability(Capability::FLAT_UNICODE_CODEPOINT, "unicode_util.cp/1");
        let binary = if item.is_integer() {
            None
        } else {
            self.record_capability(
                Capability::FLAT_UNICODE_BINARY_CODEPOINT,
                "unicode_util.cp/1",
            );
            let element = self.shapes.union([Type::Integer, Type::Binary]);
            let proper = self.shapes.list(Some(element));
            let found = self.shapes.improper_cons(Type::Integer, Type::Binary);
            let binary_error = self
                .shapes
                .tagged_tuple(vec![Type::ATOM, Type::Binary], "error");
            let input_list = self.shapes.list(Some(item));
            let list_error = self
                .shapes
                .tagged_tuple(vec![Type::ATOM, input_list], "error");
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
            .tagged_tuple(vec![Type::ATOM, Type::Binary], "error");
        let list_error = self.shapes.tagged_tuple(vec![Type::ATOM, list], "error");
        self.record_capability(Capability::TYPED_LIST, "unicode_util.cp/1");
        self.record_capability(
            Capability::FLAT_UNICODE_BINARY_CODEPOINT,
            "unicode_util.cp/1",
        );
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

    fn nested_unicode_codepoint(&mut self, value: TypedExpr, depth: usize) -> (Type, ExprKind) {
        let item = self.shapes.union([Type::Integer, Type::Binary]);
        let deep = (depth != 0).then(|| {
            self.record_capability(Capability::IMPROPER_UNICODE_CODEPOINT, "unicode_util.cp/1");
            self.deep_unicode_layout(depth)
        });
        let (proper, improper) = match &deep {
            Some(layout) => {
                let outer = layout.levels.last().expect("deep codepoint remainder");
                (outer.proper, outer.improper.expect("deep codepoint tail").0)
            }
            None => (
                self.shapes.recursive_list(item),
                self.shapes.improper_list(item, Type::Binary),
            ),
        };
        let binary_error = self
            .shapes
            .tagged_tuple(vec![Type::ATOM, Type::Binary], "error");
        let list_error = self.shapes.tagged_tuple(vec![Type::ATOM, proper], "error");
        let improper_error = deep.as_ref().map(|_| {
            self.shapes
                .tagged_tuple(vec![Type::ATOM, improper], "error")
        });
        self.record_capability(Capability::TYPED_LIST, "unicode_util.cp/1");
        self.record_capability(Capability::NESTED_UNICODE_CODEPOINT, "unicode_util.cp/1");
        (
            self.shapes.union(
                [proper, improper, binary_error, list_error]
                    .into_iter()
                    .chain(improper_error),
            ),
            ExprKind::NestedUnicodeCodepoint(NestedCodepointCall {
                value: Box::new(value),
                item,
                proper,
                improper,
                binary_error,
                list_error,
                improper_error,
                deep,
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
            Some(Shape::ImproperList { item, terminal }) => terminal.is_binary() && is_leaf(*item),
            _ => !heads.is_empty() && tail.is_binary(),
        }
}

fn chardata_value(shapes: &Shapes, ty: Type) -> bool {
    shapes
        .alternatives(&ty)
        .iter()
        .all(|&member| match shapes.get(member) {
            Some(Shape::ImproperCons { .. } | Shape::ImproperList { .. }) => {
                let (heads, terminal) = shapes.cons_prefix(member);
                heads.into_iter().all(|head| chardata_item(shapes, head))
                    && match shapes.get(terminal) {
                        Some(Shape::ImproperList { item, terminal }) => {
                            terminal.is_binary() && chardata_item(shapes, *item)
                        }
                        _ => terminal.is_binary(),
                    }
            }
            Some(Shape::RecursiveList(leaf)) => chardata_item(shapes, *leaf),
            _ => {
                member.is_binary()
                    || shapes.list_element(member).is_some_and(|element| {
                        element.is_none_or(|item| chardata_item(shapes, item))
                    })
            }
        })
}

fn chardata_item(shapes: &Shapes, ty: Type) -> bool {
    shapes
        .alternatives(&ty)
        .iter()
        .all(|&member| member.is_integer() || chardata_value(shapes, member))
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
