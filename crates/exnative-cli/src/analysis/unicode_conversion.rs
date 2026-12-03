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
    pub check_nested_leaves: bool,
    pub integer_remainder: Type,
    pub error: Type,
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
        let mut remainders = vec![Type::Binary];
        let mut nested = false;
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
                    return Err(self.reject(
                        "EXN-UNICODE-UNSUPPORTED",
                        "native Unicode conversion does not support improper lists",
                        &value.span,
                    ));
                }
                (None, _) => (),
            }
        }
        let check_nested_leaves = !invalid_leaves.is_empty();
        let nested_remainder = nested.then(|| {
            let leaf = self.shapes.union(
                [Type::Integer, Type::Binary]
                    .into_iter()
                    .chain(invalid_leaves),
            );
            let list = self.shapes.recursive_list(leaf);
            remainders.push(list);
            self.record_capability("nested-unicode-character-conversion", operation.name());
            list
        });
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
                check_nested_leaves,
                integer_remainder,
                error,
            }),
        ))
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
