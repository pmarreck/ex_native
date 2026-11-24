use crate::analysis::{ExprKind, FunctionId, Type, TypedExpr};
use crate::diagnostic::{Diagnostic, Span};
use crate::shapes::{Shape, Shapes};
use crate::wire::{Spec, SpecType};
use std::{cmp::Ordering, fmt};

pub struct Contract<'a> {
    span: &'a Span,
    arguments: &'a [SpecType],
    result: &'a SpecType,
}

impl<'a> Contract<'a> {
    pub fn for_function(specs: &'a [Spec], id: &FunctionId) -> Result<Option<Self>, Diagnostic> {
        let spec = match specs {
            [] => return Ok(None),
            [spec] => spec,
            [first, ..] => {
                return Err(Diagnostic::error(
                    "EXN-TYPESPEC",
                    format!(
                        "{id} has an overloaded @spec, which native contracts do not yet support"
                    ),
                )
                .at(first.span()));
            }
        };
        let (span, arguments, result) = match spec {
            Spec::Signature {
                span,
                arguments,
                result,
            } => (span, arguments, result),
            Spec::Unsupported { span, description } => {
                return Err(unsupported(id, span, description));
            }
        };
        if arguments.len() != id.arity {
            return Err(
                Diagnostic::error("EXN-INTERNAL", format!("invalid @spec arity for {id}")).at(span),
            );
        }
        if let Some(description) = arguments
            .iter()
            .chain([result])
            .find_map(SpecType::unsupported)
        {
            return Err(unsupported(id, span, description));
        }
        Ok(Some(Self {
            span,
            arguments,
            result,
        }))
    }

    pub fn check_arguments(
        &self,
        id: &FunctionId,
        actual: &[TypedExpr],
        call: &Span,
        shapes: &Shapes,
    ) -> Result<(), Diagnostic> {
        for (position, (expected, actual)) in self.arguments.iter().zip(actual).enumerate() {
            if !expected.accepts_expression(actual, shapes) {
                return Err(self.mismatch(
                    format!("argument {} of {id}", position + 1),
                    expected,
                    actual.ty,
                    call,
                    shapes,
                ));
            }
        }
        Ok(())
    }

    pub fn check_result(
        &self,
        id: &FunctionId,
        body: &TypedExpr,
        shapes: &Shapes,
    ) -> Result<(), Diagnostic> {
        if self.result.accepts_expression(body, shapes) {
            Ok(())
        } else {
            Err(self.mismatch(
                format!("return value of {id}"),
                self.result,
                body.ty,
                &body.span,
                shapes,
            ))
        }
    }

    pub fn recursive_result(&self, shapes: &mut Shapes) -> Option<Type> {
        self.result.native_result(shapes)
    }

    fn mismatch(
        &self,
        location: String,
        expected: &SpecType,
        actual: Type,
        span: &Span,
        shapes: &Shapes,
    ) -> Diagnostic {
        Diagnostic::error(
            "EXN-TYPE-CONTRACT",
            format!(
                "expected {expected} for the {location}, inferred {}",
                native_name(actual, shapes)
            ),
        )
        .at(span)
        .related_at(self.span, "declared @spec")
    }
}

fn unsupported(id: &FunctionId, span: &Span, description: &str) -> Diagnostic {
    Diagnostic::error(
        "EXN-TYPESPEC",
        format!("{id} uses an unsupported native typespec form {description}"),
    )
    .at(span)
}

impl SpecType {
    fn native_result(&self, shapes: &mut Shapes) -> Option<Type> {
        Some(match self {
            Self::Atom => Type::Atom,
            Self::Binary => Type::Binary,
            Self::Float => Type::Float,
            Self::Integer | Self::NonNegInteger | Self::PosInteger | Self::NegInteger => {
                Type::Integer
            }
            Self::Number => shapes.union([Type::Integer, Type::Float]),
            Self::Tuple { fields } => {
                let fields = fields
                    .iter()
                    .map(|field| field.native_result(shapes))
                    .collect::<Option<Vec<_>>>()?;
                shapes.tuple(fields)
            }
            Self::List { element } => {
                let element = element.native_result(shapes)?;
                shapes.list(Some(element))
            }
            Self::Union { members } => {
                let members = members
                    .iter()
                    .map(|member| member.native_result(shapes))
                    .collect::<Option<Vec<_>>>()?;
                shapes.union(members)
            }
            Self::Any
            | Self::AnyMap
            | Self::EmptyMap
            | Self::Map { .. }
            | Self::Unsupported { .. } => return None,
        })
    }

    fn unsupported(&self) -> Option<&str> {
        match self {
            Self::Unsupported { description } => Some(description),
            Self::List { element } => element.unsupported(),
            Self::Map { key, value } => key.unsupported().or_else(|| value.unsupported()),
            Self::Tuple { fields } | Self::Union { members: fields } => {
                fields.iter().find_map(Self::unsupported)
            }
            Self::Any
            | Self::Atom
            | Self::Binary
            | Self::Float
            | Self::Integer
            | Self::NonNegInteger
            | Self::PosInteger
            | Self::NegInteger
            | Self::Number
            | Self::AnyMap
            | Self::EmptyMap => None,
        }
    }

    fn accepts(&self, actual: Type, shapes: &Shapes) -> bool {
        if let Some(Shape::Union(members)) = shapes.get(actual) {
            return members.iter().all(|ty| self.accepts(*ty, shapes));
        }
        match self {
            Self::Any => true,
            Self::Atom => actual == Type::Atom,
            Self::Binary => actual == Type::Binary,
            Self::Float => actual == Type::Float,
            Self::Integer | Self::NonNegInteger | Self::PosInteger | Self::NegInteger => {
                actual == Type::Integer
            }
            Self::Number => matches!(actual, Type::Integer | Type::Float),
            Self::AnyMap => matches!(
                shapes.get(actual),
                Some(Shape::Map(_) | Shape::Struct { .. })
            ),
            Self::EmptyMap => matches!(shapes.get(actual), Some(Shape::Map(None))),
            Self::Map { key, value } => match shapes.get(actual) {
                Some(Shape::Map(None)) => true,
                Some(Shape::Map(Some((keys, values)))) => {
                    key.accepts(*keys, shapes) && value.accepts(*values, shapes)
                }
                Some(Shape::Struct { fields, .. }) => {
                    key.accepts(Type::Atom, shapes)
                        && value.accepts(Type::Atom, shapes)
                        && fields.iter().all(|(_, ty)| value.accepts(*ty, shapes))
                }
                _ => false,
            },
            Self::List { element } => shapes
                .list_element(actual)
                .is_some_and(|ty| ty.is_none_or(|ty| element.accepts(ty, shapes))),
            Self::Tuple { fields } => match shapes.get(actual) {
                Some(Shape::Tuple(types)) => {
                    fields.len() == types.len()
                        && fields
                            .iter()
                            .zip(types)
                            .all(|(field, ty)| field.accepts(*ty, shapes))
                }
                _ => false,
            },
            Self::Union { members } => members.iter().any(|member| member.accepts(actual, shapes)),
            Self::Unsupported { .. } => {
                unreachable!("unsupported contracts rejected before validation")
            }
        }
    }

    // Check the sign of values that are visible here. A declaration never changes
    // the integer layout or supplies a value fact to code generation.
    fn accepts_expression(&self, value: &TypedExpr, shapes: &Shapes) -> bool {
        if !self.accepts(value.ty, shapes) {
            return false;
        }
        match (&value.kind, self) {
            (ExprKind::Integer(integer), _) => self.accepts_sign(integer.cmp(&0)),
            (ExprKind::LargeInteger(decimal), _) => {
                self.accepts_sign(if decimal.starts_with('-') {
                    Ordering::Less
                } else {
                    Ordering::Greater
                })
            }
            (ExprKind::Block(items), _) => items
                .last()
                .is_none_or(|last| self.accepts_expression(last, shapes)),
            (ExprKind::Case { clauses, .. }, _) => clauses.iter().all(|clause| {
                clause.body.diverges() || self.accepts_expression(&clause.body, shapes)
            }),
            (ExprKind::Cond(clauses), _) => clauses
                .iter()
                .all(|(_, body)| body.diverges() || self.accepts_expression(body, shapes)),
            (ExprKind::Tuple(items), Self::Tuple { fields }) => fields
                .iter()
                .zip(items)
                .all(|(field, item)| field.accepts_expression(item, shapes)),
            (ExprKind::List { items, tail }, Self::List { element }) => {
                items
                    .iter()
                    .all(|item| element.accepts_expression(item, shapes))
                    && tail
                        .as_ref()
                        .is_none_or(|rest| self.accepts_expression(rest, shapes))
            }
            (ExprKind::Tuple(_) | ExprKind::List { .. }, Self::Union { members }) => members
                .iter()
                .any(|member| member.accepts_expression(value, shapes)),
            _ => true,
        }
    }

    fn accepts_sign(&self, sign: Ordering) -> bool {
        match self {
            Self::Any | Self::Integer | Self::Number => true,
            Self::NonNegInteger => sign != Ordering::Less,
            Self::PosInteger => sign == Ordering::Greater,
            Self::NegInteger => sign == Ordering::Less,
            Self::Union { members } => members.iter().any(|member| member.accepts_sign(sign)),
            _ => false,
        }
    }
}

impl fmt::Display for SpecType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Any => f.write_str("term()"),
            Self::Atom => f.write_str("atom()"),
            Self::Binary => f.write_str("binary()"),
            Self::Float => f.write_str("float()"),
            Self::Integer => f.write_str("integer()"),
            Self::NonNegInteger => f.write_str("non_neg_integer()"),
            Self::PosInteger => f.write_str("pos_integer()"),
            Self::NegInteger => f.write_str("neg_integer()"),
            Self::Number => f.write_str("number()"),
            Self::AnyMap => f.write_str("map()"),
            Self::EmptyMap => f.write_str("%{}"),
            Self::Map { key, value } => write!(f, "%{{optional({key}) => {value}}}"),
            Self::List { element } => write!(f, "[{element}]"),
            Self::Tuple { fields } => write!(f, "{{{}}}", join_specs(fields, ", ")),
            Self::Union { members } => f.write_str(&join_specs(members, " | ")),
            Self::Unsupported { description } => f.write_str(description),
        }
    }
}

fn join_specs(types: &[SpecType], separator: &str) -> String {
    types
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(separator)
}

fn native_name(ty: Type, shapes: &Shapes) -> &'static str {
    match ty {
        Type::Atom => "atom()",
        Type::Binary => "binary()",
        Type::Bitstring => "bitstring()",
        Type::BinaryList => "[binary()]",
        Type::Float => "float()",
        Type::Integer => "integer()",
        Type::Shape(_) => match shapes.get(ty).expect("interned native type") {
            Shape::List(_) => "a proper list",
            Shape::Tuple(_) => "a fixed-shape tuple",
            Shape::Map(_) => "a typed map",
            Shape::Struct { .. } => "a struct",
            Shape::Function { .. } => "a named function capture",
            Shape::Closure { .. } => "an anonymous function",
            Shape::RegexProgram => "a compiled regex pattern",
            Shape::Union(_) => "a finite union",
        },
    }
}
