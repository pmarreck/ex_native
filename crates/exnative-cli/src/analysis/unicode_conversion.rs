use super::{Analyzer, ExprKind, Type, TypedExpr};
use crate::diagnostic::Diagnostic;
use crate::shapes::{Shape, Shapes};

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
pub enum UnicodeConversion {
    Binary,
    List,
    EncodedBinary,
}

impl UnicodeConversion {
    pub(super) fn resolve(name: &str, arity: usize) -> Option<Self> {
        Some(match (name, arity) {
            ("characters_to_binary", 1) => Self::Binary,
            ("characters_to_list", 1) => Self::List,
            ("characters_to_binary", 3) => Self::EncodedBinary,
            _ => return None,
        })
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Binary => "unicode.characters_to_binary/1",
            Self::List => "unicode.characters_to_list/1",
            Self::EncodedBinary => "unicode.characters_to_binary/3",
        }
    }
}

pub struct UnicodeConversionCall {
    pub value: Box<TypedExpr>,
    pub latin1_input: bool,
    pub latin1_output: bool,
    pub output: Type,
    pub remainder: Type,
    pub nested_remainder: Option<Type>,
    pub improper_remainder: Option<ImproperUnicodeLayout>,
    pub deep_remainder: Option<DeepUnicodeLayout>,
    pub check_nested_leaves: bool,
    pub integer_remainder: Type,
    pub error: Type,
}

pub struct ImproperUnicodeLayout {
    pub list: Type,
    pub item: Type,
    pub pending: Type,
}

pub struct DeepUnicodeLayout {
    pub scalar: Type,
    pub levels: Vec<UnicodeRemainderLevel>,
}

pub struct UnicodeRemainderLevel {
    pub proper: Type,
    pub proper_item: Type,
    pub improper: Option<(Type, Type)>,
}

impl Analyzer<'_> {
    pub(super) fn unicode_conversion(
        &mut self,
        operation: UnicodeConversion,
        mut args: impl Iterator<Item = TypedExpr>,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let value = args.next().expect("Unicode conversion input");
        let (latin1_input, latin1_output) = if operation == UnicodeConversion::EncodedBinary {
            let input = args.next().expect("source encoding");
            let output = args.next().expect("destination encoding");
            let latin1 =
                |value: &TypedExpr| matches!(&value.kind, ExprKind::Atom(name) if name == "latin1");
            let utf8 = |value: &TypedExpr| matches!(&value.kind, ExprKind::Atom(name) if matches!(name.as_str(), "utf8" | "unicode"));
            if !(latin1(&input) || utf8(&input)) || !(latin1(&output) || utf8(&output)) {
                return Err(self.reject(
                    "EXN-UNICODE-UNSUPPORTED",
                    "Unicode conversion supports literal UTF-8 or Latin-1 encodings",
                    &input.span,
                ));
            }
            (latin1(&input), latin1(&output))
        } else {
            (false, false)
        };
        let integers = self.shapes.list(Some(Type::Integer));
        let integer_remainder = if latin1_output {
            let item = self.shapes.union([Type::Integer, integers]);
            self.shapes.list(Some(item))
        } else {
            integers
        };
        let deep = self
            .shapes
            .alternatives(&value.ty)
            .iter()
            .filter_map(|&member| {
                let (depth, improper_root) = self.shapes.unicode_improper_depth(member);
                (depth > usize::from(improper_root)).then_some(depth)
            })
            .max();
        if let Some(depth) = deep {
            if latin1_output {
                return Err(self.reject(
                    "EXN-UNICODE-UNSUPPORTED",
                    "native Latin-1 output requires binary or flat integer-list input",
                    &value.span,
                ));
            }
            let output = if operation == UnicodeConversion::List {
                integers
            } else {
                Type::Binary
            };
            let layout = self.deep_unicode_layout(depth);
            let level = layout.levels.last().expect("deep Unicode remainder levels");
            let improper = level.improper.expect("deep Unicode improper remainder").0;
            let remainder = self.shapes.union([Type::Binary, level.proper, improper]);
            let error = self.shapes.tuple(vec![Type::Atom, output, remainder]);
            self.record_capability("nested-unicode-character-conversion", operation.name());
            self.record_capability("utf8-chardata", operation.name());
            self.record_capability("typed-list", operation.name());
            return Ok((
                self.shapes.union([output, error]),
                ExprKind::UnicodeConversion(UnicodeConversionCall {
                    value: Box::new(value),
                    latin1_input,
                    latin1_output,
                    output,
                    remainder,
                    nested_remainder: None,
                    improper_remainder: None,
                    deep_remainder: Some(layout),
                    check_nested_leaves: true,
                    integer_remainder,
                    error,
                }),
            ));
        }
        let mut remainders = vec![Type::Binary];
        let mut nested = false;
        let mut improper = false;
        let mut invalid_leaves = Vec::new();
        for &member in self.shapes.alternatives(&value.ty) {
            let proper_list = self.shapes.list_element(member);
            match (proper_list, self.shapes.get(member)) {
                (Some(Some(Type::Integer)), _) => remainders.push(integer_remainder),
                (Some(None), _) => (),
                (Some(Some(_)), _) | (_, Some(Shape::RecursiveList(_))) => {
                    let prior_leaves = invalid_leaves.len();
                    if latin1_output
                        || !unicode_leaf_types(&self.shapes, member, &mut invalid_leaves)
                        || (latin1_input && invalid_leaves.len() > prior_leaves)
                    {
                        let message = if latin1_output {
                            "native Latin-1 output requires binary or flat integer-list input"
                        } else {
                            "unsupported leaf layout in native Unicode conversion"
                        };
                        return Err(self.reject("EXN-UNICODE-UNSUPPORTED", message, &value.span));
                    }
                    nested = true;
                }
                (None, Some(Shape::ImproperCons { .. } | Shape::ImproperList { .. })) => {
                    let (mut heads, terminal) = self.shapes.cons_prefix(member);
                    let terminal = match self.shapes.get(terminal) {
                        Some(Shape::ImproperList { item, terminal }) => {
                            heads.push(*item);
                            *terminal
                        }
                        _ => terminal,
                    };
                    if !self.shapes.alternatives(&terminal).contains(&Type::Binary) {
                        continue;
                    }
                    let prior_leaves = invalid_leaves.len();
                    if latin1_output
                        || !heads
                            .into_iter()
                            .all(|head| unicode_leaf_types(&self.shapes, head, &mut invalid_leaves))
                        || (latin1_input && invalid_leaves.len() > prior_leaves)
                    {
                        return Err(self.reject(
                            "EXN-UNICODE-UNSUPPORTED",
                            "unsupported head layout or output encoding in native improper chardata conversion",
                            &value.span,
                        ));
                    }
                    nested = true;
                    improper = true;
                }
                (None, _) => (),
            }
        }
        let check_nested_leaves = !invalid_leaves.is_empty();
        let (nested_remainder, improper_remainder) = if nested {
            let leaf = self.shapes.union(
                [Type::Integer, Type::Binary]
                    .into_iter()
                    .chain(invalid_leaves),
            );
            let list = self.shapes.recursive_list(leaf);
            remainders.push(list);
            self.record_capability("nested-unicode-character-conversion", operation.name());
            let improper = improper.then(|| {
                let item = self.shapes.union([leaf, list]);
                let list = self.shapes.improper_list(item, Type::Binary);
                let pending_item = self.shapes.union([Type::Binary, list]);
                let pending = self.shapes.list(Some(pending_item));
                remainders.extend([list, pending]);
                ImproperUnicodeLayout {
                    list,
                    item,
                    pending,
                }
            });
            (Some(list), improper)
        } else {
            (None, None)
        };
        let output = if operation == UnicodeConversion::List {
            integers
        } else {
            Type::Binary
        };
        let remainder = self.shapes.union(remainders);
        let error = self.shapes.tuple(vec![Type::Atom, output, remainder]);
        self.record_capability("utf8-chardata", operation.name());
        self.record_capability("typed-list", operation.name());
        Ok((
            self.shapes.union([output, error]),
            ExprKind::UnicodeConversion(UnicodeConversionCall {
                value: Box::new(value),
                latin1_input,
                latin1_output,
                output,
                remainder,
                nested_remainder,
                improper_remainder,
                deep_remainder: None,
                check_nested_leaves,
                integer_remainder,
                error,
            }),
        ))
    }

    pub(super) fn deep_unicode_layout(&mut self, depth: usize) -> DeepUnicodeLayout {
        let scalar = self.shapes.union([Type::Integer, Type::Binary]);
        let mut levels = vec![UnicodeRemainderLevel {
            proper: self.shapes.recursive_list(scalar),
            proper_item: scalar,
            improper: None,
        }];
        for _ in 0..depth {
            let prior = levels.last().expect("base Unicode layout");
            let item = self.shapes.union(
                [scalar, prior.proper]
                    .into_iter()
                    .chain(prior.improper.map(|(improper, _)| improper)),
            );
            let improper = self.shapes.improper_list(item, Type::Binary);
            let proper_item = self.shapes.union([scalar, improper]);
            levels.push(UnicodeRemainderLevel {
                proper: self.shapes.recursive_list(proper_item),
                proper_item,
                improper: Some((improper, item)),
            });
        }
        DeepUnicodeLayout { scalar, levels }
    }
}

impl Shapes {
    pub(super) fn unicode_improper_depth(&self, ty: Type) -> (usize, bool) {
        match self.get(ty) {
            Some(Shape::Union(members)) => (
                members
                    .iter()
                    .map(|&ty| self.unicode_improper_depth(ty).0)
                    .max()
                    .unwrap_or(0),
                false,
            ),
            Some(Shape::ImproperCons { .. } | Shape::ImproperList { .. }) => {
                let (mut heads, terminal) = self.cons_prefix(ty);
                if let Some(Shape::ImproperList { item, .. }) = self.get(terminal) {
                    heads.push(*item);
                }
                (
                    1 + heads
                        .into_iter()
                        .map(|head| self.unicode_improper_depth(head).0)
                        .max()
                        .unwrap_or(0),
                    true,
                )
            }
            Some(Shape::RecursiveList(leaf)) => (self.unicode_improper_depth(*leaf).0, false),
            _ => (
                self.list_element(ty)
                    .flatten()
                    .map_or(0, |item| self.unicode_improper_depth(item).0),
                false,
            ),
        }
    }
}

fn unicode_leaf_types(shapes: &Shapes, ty: Type, invalid: &mut Vec<Type>) -> bool {
    shapes.alternatives(&ty).iter().all(|&member| {
        match (member, shapes.list_element(member), shapes.get(member)) {
            (Type::Binary | Type::Integer, _, _) | (_, Some(None), _) => true,
            (_, Some(Some(element)), _) => unicode_leaf_types(shapes, element, invalid),
            (_, _, Some(Shape::RecursiveList(element))) => {
                unicode_leaf_types(shapes, *element, invalid)
            }
            (Type::Atom | Type::Float, _, _) | (_, _, Some(Shape::Tuple(_) | Shape::Map(..))) => {
                invalid.push(member);
                true
            }
            _ => false,
        }
    })
}
