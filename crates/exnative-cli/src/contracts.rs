use crate::analysis::{ExprKind, ForCollection, FunctionId, Type, TypedExpr};
use crate::diagnostic::{Diagnostic, Span};
use crate::int_checked::Unary;
use crate::shapes::{Shape, Shapes};
use crate::wire::{Spec, SpecRoot, SpecType};
use std::cmp::Ordering;
#[cfg(feature = "independent")]
mod atoms;
mod display;
mod never;
use display::native_name;

pub struct Contract<'a> {
    span: &'a Span,
    arguments: &'a [SpecRoot],
    result: &'a SpecType,
}

struct ValueScope<'a> {
    input: ValueInput<'a>,
    parent: Option<&'a ValueScope<'a>>,
}

enum ValueInput<'a> {
    Case {
        subjects: &'a [TypedExpr],
        bindings: &'a [(u32, TypedExpr)],
    },
    Try(&'a TypedExpr),
}

fn resolved_value<'a>(
    expression: &TypedExpr,
    mut scope: Option<&'a ValueScope<'a>>,
) -> Option<(&'a TypedExpr, Option<&'a ValueScope<'a>>)> {
    while let Some(frame) = scope {
        let (resolved, value_scope) = match (&expression.kind, &frame.input) {
            (ExprKind::CaseValue { subject, steps }, ValueInput::Case { subjects, .. })
                if steps.is_empty() =>
            {
                (subjects.get(*subject), frame.parent)
            }
            (ExprKind::Variable(version), ValueInput::Case { bindings, .. }) => {
                let Some((_, value)) = bindings.iter().find(|(binding, _)| binding == version)
                else {
                    scope = frame.parent;
                    continue;
                };
                (Some(value), Some(frame))
            }
            (ExprKind::TryValue, ValueInput::Try(value)) => (Some(*value), frame.parent),
            _ => {
                scope = frame.parent;
                continue;
            }
        };
        return resolved
            .filter(|value| value.ty.canonical_key() == expression.ty.canonical_key())
            .map(|value| (value, value_scope));
    }
    None
}

fn literal_sign(expression: &TypedExpr, scope: Option<&ValueScope<'_>>) -> Option<Ordering> {
    if let Some((value, outer)) = resolved_value(expression, scope) {
        return literal_sign(value, outer);
    }
    match &expression.kind {
        ExprKind::Integer(value) => Some(value.cmp(&0)),
        ExprKind::LargeInteger(decimal) => Some(if decimal.starts_with('-') {
            Ordering::Less
        } else {
            Ordering::Greater
        }),
        ExprKind::Block(items) => literal_sign(items.last()?, scope),
        ExprKind::ActorWait { after, .. } => literal_sign(after, scope),
        ExprKind::ActorSend { value, .. } => literal_sign(value, scope),
        ExprKind::IntegerUnary(operation, value) => {
            let sign = literal_sign(value, scope)?;
            match operation {
                Unary::Plus => Some(sign),
                Unary::Negate => Some(sign.reverse()),
                Unary::Abs if sign == Ordering::Less => Some(Ordering::Greater),
                Unary::Abs => Some(sign),
                Unary::BitNot => None,
            }
        }
        _ => None,
    }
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
            .find_map(|ty| ty.unsupported())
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
        never_returns: &impl Fn(&FunctionId) -> bool,
    ) -> Result<(), Diagnostic> {
        // A body that never returns has no value that could be wrong.
        if never::never_returns(body, never_returns) || self.result.accepts_expression(body, shapes)
        {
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

    pub fn never_returns(&self) -> bool {
        never::is_never(self.result)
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
            Self::Atom => Type::ATOM,
            #[cfg(feature = "independent")]
            // A signature cannot establish a dispatch fact about the value.
            Self::LiteralAtom { .. } => Type::ATOM,
            Self::Pid => shapes.actor_pid(),
            Self::Reference => shapes.actor_reference(),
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
            // No value has this type. A raise has the same placeholder.
            Self::NoReturn => Type::ATOM,
            Self::Union { .. } if never::is_never(self) => Type::ATOM,
            Self::Union { members } => {
                let members = members
                    .iter()
                    .filter(|member| !never::is_never(member))
                    .map(|member| member.native_result(shapes))
                    .collect::<Option<Vec<_>>>()?;
                shapes.union(members)
            }
            Self::EmptyMap => shapes.map(None),
            Self::Map { key, value } => {
                let key = key.native_result(shapes)?;
                let value = value.native_result(shapes)?;
                if !shapes.is_map_key(key) {
                    return None;
                }
                shapes.map(Some((key, value)))
            }
            Self::Any | Self::AnyMap | Self::Unsupported { .. } => return None,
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
            #[cfg(feature = "independent")]
            Self::LiteralAtom { .. } => None,
            Self::Any
            | Self::Atom
            | Self::Pid
            | Self::Reference
            | Self::Binary
            | Self::Float
            | Self::Integer
            | Self::NonNegInteger
            | Self::PosInteger
            | Self::NegInteger
            | Self::Number
            | Self::NoReturn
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
            Self::NoReturn => false,
            Self::Atom => actual.is_atom(),
            #[cfg(feature = "independent")]
            Self::LiteralAtom { name } => {
                actual.is_atom()
                    && shapes.can_be_atom(actual, name)
                    && shapes
                        .exact_atoms(actual)
                        .is_none_or(|names| names.len() == 1)
            }
            Self::Pid => matches!(shapes.get(actual), Some(Shape::ActorPid)),
            Self::Reference => matches!(shapes.get(actual), Some(Shape::ActorReference)),
            Self::Binary => actual.is_binary(),
            Self::Float => actual.is_float(),
            Self::Integer | Self::NonNegInteger | Self::PosInteger | Self::NegInteger => {
                actual.is_integer()
            }
            Self::Number => matches!(actual, Type::Integer | Type::Float),
            Self::AnyMap => matches!(
                shapes.get(actual),
                Some(Shape::Map(..) | Shape::Struct { .. })
            ),
            Self::EmptyMap => matches!(shapes.get(actual), Some(Shape::Map(None, _))),
            Self::Map { key, value } => match shapes.get(actual) {
                Some(Shape::Map(None, _)) => true,
                Some(Shape::Map(Some((keys, values)), _)) => {
                    key.accepts(*keys, shapes) && value.accepts(*values, shapes)
                }
                Some(Shape::Struct { fields, .. }) => {
                    key.accepts(Type::ATOM, shapes)
                        && value.accepts(Type::ATOM, shapes)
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
            Self::Union { members } => {
                #[cfg(feature = "independent")]
                if self.covers_atom_alternatives(actual, shapes) {
                    return true;
                }
                members.iter().any(|member| member.accepts(actual, shapes))
            }
            Self::Unsupported { .. } => {
                unreachable!("unsupported contracts rejected before validation")
            }
        }
    }

    // Check visible branches before their types are joined. Joining can lose
    // the association between a tuple's tag and its payload. A declaration
    // never supplies a value fact to code generation.
    fn accepts_expression(&self, value: &TypedExpr, shapes: &Shapes) -> bool {
        if self.refines_values() {
            self.accepts_value(value, shapes, None)
        } else {
            self.accepts(value.ty, shapes)
        }
    }

    fn refines_values(&self) -> bool {
        match self {
            #[cfg(feature = "independent")]
            Self::LiteralAtom { .. } => true,
            Self::NonNegInteger | Self::PosInteger | Self::NegInteger => true,
            Self::List { element } => element.refines_values(),
            Self::Tuple { fields } | Self::Union { members: fields } => {
                fields.iter().any(Self::refines_values)
            }
            _ => false,
        }
    }

    fn accepts_value(
        &self,
        value: &TypedExpr,
        shapes: &Shapes,
        scope: Option<&ValueScope<'_>>,
    ) -> bool {
        if let Some((value, outer)) = resolved_value(value, scope) {
            return self.accepts_value(value, shapes, outer);
        }
        if let Some(sign) = literal_sign(value, scope) {
            return self.accepts_sign(sign);
        }
        match (&value.kind, self) {
            (ExprKind::Block(items), _) => items
                .last()
                .is_none_or(|last| self.accepts_value(last, shapes, scope)),
            (
                ExprKind::Case {
                    subjects,
                    clauses,
                    failure,
                    ..
                },
                _,
            ) => clauses.iter().enumerate().all(|(index, clause)| {
                if index + 1 == clauses.len()
                    && let crate::analysis::MatchFailure::WithPassthrough(types) = failure
                {
                    return types.iter().all(|ty| self.accepts(*ty, shapes));
                }
                let frame = ValueScope {
                    input: ValueInput::Case {
                        subjects,
                        bindings: &clause.bindings,
                    },
                    parent: scope,
                };
                clause.body.diverges() || self.accepts_value(&clause.body, shapes, Some(&frame))
            }),
            (ExprKind::Cond(clauses), _) => clauses
                .iter()
                .all(|(_, body)| body.diverges() || self.accepts_value(body, shapes, scope)),
            (
                ExprKind::TryAfter {
                    body,
                    cleanup,
                    on_error,
                },
                _,
            ) => (!on_error && cleanup.diverges()) || self.accepts_value(body, shapes, scope),
            (ExprKind::ActorWait { after, .. }, _) => {
                after.diverges() || self.accepts_value(after, shapes, scope)
            }
            (ExprKind::ActorReceive { matcher, after, .. }, _) => {
                (matcher.diverges() || self.accepts_value(matcher, shapes, scope))
                    && after.as_ref().is_none_or(|(_, result)| {
                        result.diverges() || self.accepts_value(result, shapes, scope)
                    })
            }
            (ExprKind::ActorSend { value, .. }, _) => self.accepts_value(value, shapes, scope),
            (
                ExprKind::TryHandle {
                    body,
                    success,
                    rescues,
                    caught,
                },
                _,
            ) => {
                let frame = ValueScope {
                    input: ValueInput::Try(body),
                    parent: scope,
                };
                success.as_deref().is_none_or(|value| {
                    value.diverges() || self.accepts_value(value, shapes, Some(&frame))
                }) && rescues
                    .iter()
                    .map(|handler| &handler.body)
                    .chain(caught.iter().map(|(_, handler)| handler.as_ref()))
                    .all(|handler| handler.diverges() || self.accepts_value(handler, shapes, scope))
            }
            _ if !self.accepts(value.ty, shapes) => false,
            (ExprKind::Tuple(items), Self::Tuple { fields }) => fields
                .iter()
                .zip(items)
                .all(|(field, item)| field.accepts_value(item, shapes, scope)),
            (ExprKind::List { items, tail }, Self::List { element }) => {
                items
                    .iter()
                    .all(|item| element.accepts_value(item, shapes, scope))
                    && tail
                        .as_ref()
                        .is_none_or(|rest| self.accepts_value(rest, shapes, scope))
            }
            (
                ExprKind::ForCollect {
                    body,
                    collection: ForCollection::List,
                    ..
                },
                Self::List { element },
            ) => element.accepts_yields(body, shapes, scope),
            #[cfg(feature = "independent")]
            (ExprKind::Tuple(items), Self::Union { .. }) => {
                self.accepts_tuple(items, shapes, scope)
            }
            #[cfg(not(feature = "independent"))]
            (ExprKind::Tuple(_), Self::Union { members }) => members
                .iter()
                .any(|member| member.accepts_value(value, shapes, scope)),
            (
                ExprKind::List { .. }
                | ExprKind::ForCollect {
                    collection: ForCollection::List,
                    ..
                },
                Self::Union { members },
            ) => members
                .iter()
                .any(|member| member.accepts_value(value, shapes, scope)),
            _ => true,
        }
    }

    fn accepts_yields(
        &self,
        flow: &TypedExpr,
        shapes: &Shapes,
        scope: Option<&ValueScope<'_>>,
    ) -> bool {
        match &flow.kind {
            ExprKind::ForYield { value, .. } => self.accepts_value(value, shapes, scope),
            ExprKind::ForLoop { body, .. } | ExprKind::ForFilter { body, .. } => {
                self.accepts_yields(body, shapes, scope)
            }
            ExprKind::Block(items) => items
                .iter()
                .all(|item| self.accepts_yields(item, shapes, scope)),
            ExprKind::Case {
                subjects, clauses, ..
            } => clauses.iter().all(|clause| {
                let frame = ValueScope {
                    input: ValueInput::Case {
                        subjects,
                        bindings: &clause.bindings,
                    },
                    parent: scope,
                };
                self.accepts_yields(&clause.body, shapes, Some(&frame))
            }),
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
