use super::{Analyzer, ExprKind, Type, TypedExpr};
use crate::diagnostic::Diagnostic;
use crate::shapes::Shape;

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
    pub latin1: bool,
    pub output: Type,
    pub remainder: Type,
    pub error: Type,
}

impl Analyzer<'_> {
    pub(super) fn unicode_conversion(
        &mut self,
        operation: UnicodeConversion,
        mut args: impl Iterator<Item = TypedExpr>,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let value = args.next().expect("Unicode conversion input");
        let latin1 = if operation == UnicodeConversion::EncodedBinary {
            let input = args.next().expect("source encoding");
            let output = args.next().expect("destination encoding");
            let latin1 = matches!(&input.kind, ExprKind::Atom(name) if name == "latin1");
            let utf8 = |value: &TypedExpr| matches!(&value.kind, ExprKind::Atom(name) if matches!(name.as_str(), "utf8" | "unicode"));
            if !(latin1 || utf8(&input)) || !utf8(&output) {
                return Err(self.reject(
                    "EXN-UNICODE-UNSUPPORTED",
                    "Unicode conversion supports literal UTF-8 or Latin-1 input and UTF-8 output",
                    &input.span,
                ));
            }
            latin1
        } else {
            false
        };
        let integers = self.shapes.list(Some(Type::Integer));
        let mut remainders = vec![Type::Binary];
        for &member in self.shapes.alternatives(&value.ty) {
            match self.shapes.list_element(member) {
                Some(Some(Type::Integer)) => remainders.push(integers),
                Some(Some(_)) => {
                    return Err(self.reject(
                        "EXN-UNICODE-UNSUPPORTED",
                        "this Unicode conversion requires binary or flat integer-list character data",
                        &value.span,
                    ));
                }
                None if matches!(
                    self.shapes.get(member),
                    Some(
                        Shape::RecursiveList(_)
                            | Shape::ImproperCons { .. }
                            | Shape::ImproperList { .. }
                    )
                ) =>
                {
                    return Err(self.reject(
                        "EXN-UNICODE-UNSUPPORTED",
                        "this Unicode conversion requires binary or flat integer-list character data",
                        &value.span,
                    ));
                }
                _ => (),
            }
        }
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
                latin1,
                output,
                remainder,
                error,
            }),
        ))
    }
}
