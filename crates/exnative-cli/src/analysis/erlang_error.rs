use super::{
    Analyzer, CaseClause, ExprKind, MatchCheck, MatchException, MatchFailure, MatchStep, Type,
    TypedExpr,
};
use crate::analysis::Capability;
use crate::compare::Comparison;
use crate::diagnostic::{Diagnostic, Span};
use crate::shapes::Shape;

/// A variant of a subject whose leading tag may need a runtime check.
pub(super) struct ErrorOperand<'a> {
    root: &'a TypedExpr,
    variant: Option<usize>,
    layout: Type,
}

impl ErrorOperand<'_> {
    pub(super) fn member(
        root: &TypedExpr,
        variant: Option<usize>,
        layout: Type,
    ) -> ErrorOperand<'_> {
        ErrorOperand {
            root,
            variant,
            layout,
        }
    }
    pub(super) fn value(&self, ty: Type, field: Option<usize>) -> TypedExpr {
        let steps = self
            .variant
            .into_iter()
            .map(MatchStep::Variant)
            .chain(field.into_iter().map(MatchStep::Field))
            .collect();
        TypedExpr {
            id: format!("{}.error.{:?}.{field:?}", self.root.id, self.variant),
            span: self.root.span.clone(),
            ty,
            kind: ExprKind::CaseValue { subject: 0, steps },
        }
    }

    fn expression(&self, ty: Type, kind: ExprKind) -> TypedExpr {
        TypedExpr {
            id: format!("{}.normalize-error", self.root.id),
            span: self.root.span.clone(),
            ty,
            kind,
        }
    }

    pub(super) fn clause(
        &self,
        shapes: &mut crate::shapes::Shapes,
        tag: Option<(&str, Type)>,
        outcome: ExprKind,
    ) -> CaseClause {
        let mut checks = Vec::new();
        if let Some(member) = self.variant {
            checks.push(MatchCheck::Variant {
                value: self.expression(
                    self.root.ty,
                    ExprKind::CaseValue {
                        subject: 0,
                        steps: Vec::new(),
                    },
                ),
                member,
                id: member,
            });
        }
        if let Some((tag, ty)) = tag {
            checks.push(MatchCheck::Predicate(self.expression(
                Type::ATOM,
                ExprKind::Compare(
                    Comparison::ExactEqual,
                    Box::new(self.value(ty, Some(0))),
                    Box::new(self.expression(shapes.atom(tag), ExprKind::Atom(tag.to_owned()))),
                ),
            )));
        }
        CaseClause {
            checks,
            bindings: Vec::new(),
            guards: Vec::new(),
            body: self.expression(Type::ATOM, outcome),
        }
    }
}

impl Analyzer<'_> {
    pub(super) fn dynamic_erlang_error(
        &mut self,
        reason: TypedExpr,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let reason_type = reason.ty;
        let variants = self.shapes.alternatives(&reason_type).to_vec();
        let mut clauses = Vec::new();
        for (index, layout) in variants.iter().copied().enumerate() {
            let operand = ErrorOperand {
                root: &reason,
                variant: (variants.len() > 1).then_some(index),
                layout,
            };
            let handled = self.normalized_tuple_errors(&operand, &mut clauses);
            if self
                .shapes
                .tuple_tags_covered(reason_type, layout, &handled)
            {
                continue;
            }
            // Check each concrete layout, retaining the same unknown-map
            // diagnostic and actor boundary rules as a direct raise.
            let value = match self.exception_struct_raise(operand.value(layout, None), span)? {
                Ok((_, raised)) => {
                    clauses.push(operand.clause(&mut self.shapes, None, raised));
                    continue;
                }
                Err(plain) => Box::new(plain),
            };
            let plain = if layout.is_atom() {
                ExprKind::ErlangAtomRaise {
                    reason: value,
                    origin: self.stack_origin(),
                }
            } else {
                ExprKind::ErlangRaise {
                    reason: value,
                    origin: self.source_origin().map(crate::analysis::RaiseOrigin::Call),
                }
            };
            clauses.push(operand.clause(&mut self.shapes, None, plain));
        }
        self.record_capability(Capability::ERLANG_ERROR, "erlang.error/1");
        Ok(self.case_expression(vec![reason], clauses, true, MatchFailure::Unreachable))
    }

    fn normalized_tuple_errors(
        &mut self,
        operand: &ErrorOperand<'_>,
        clauses: &mut Vec<CaseClause>,
    ) -> Vec<&'static str> {
        let Some(Shape::Tuple(fields)) = self.shapes.get(operand.layout).cloned() else {
            return Vec::new();
        };
        let Some(&tag_type) = fields.first() else {
            return Vec::new();
        };
        if !self
            .shapes
            .alternatives(&tag_type)
            .iter()
            .any(|member| member.is_atom())
        {
            return Vec::new();
        }
        let mut handled = Vec::new();
        let possible = |this: &Self, name| {
            this.shapes
                .may_have_tuple_tag(operand.root.ty, operand.layout, name)
        };
        let origin = self.source_origin();
        match fields.as_slice() {
            [_, payload] => {
                for tag in [
                    "badmatch",
                    "badfun",
                    "badkey",
                    "badmap",
                    "case_clause",
                    "else_clause",
                    "try_clause",
                ] {
                    if possible(self, tag) {
                        handled.push(tag);
                        let exception = MatchException::explicit_error(tag)
                            .expect("normalized Erlang error tag");
                        clauses.push(operand.clause(
                            &mut self.shapes,
                            Some((tag, tag_type)),
                            ExprKind::ErlangMatchRaise {
                                exception,
                                value: Box::new(operand.value(*payload, Some(1))),
                                origin: origin.clone(),
                            },
                        ));
                    }
                }
                if possible(self, "badarg") {
                    handled.push("badarg");
                    let atom = operand
                        .expression(self.shapes.atom("badarg"), ExprKind::Atom("badarg".into()));
                    let ty = self
                        .shapes
                        .tagged_tuple(vec![Type::ATOM, *payload], "badarg");
                    let value = operand.expression(
                        ty,
                        ExprKind::Tuple(vec![atom, operand.value(*payload, Some(1))]),
                    );
                    clauses.push(operand.clause(
                        &mut self.shapes,
                        Some(("badarg", tag_type)),
                        ExprKind::ErlangRaise {
                            reason: Box::new(value),
                            origin: origin.clone().map(crate::analysis::RaiseOrigin::Call),
                        },
                    ));
                }
                if possible(self, "badarity")
                    && let Some(clause) = self.dynamic_bad_arity(operand, tag_type, *payload)
                {
                    handled.push("badarity");
                    clauses.push(clause);
                }
            }
            [_, key, term] => {
                if possible(self, "badkey") {
                    handled.push("badkey");
                    let ty = self.shapes.tuple(vec![*key, *term]);
                    let pair = vec![operand.value(*key, Some(1)), operand.value(*term, Some(2))];
                    clauses.push(operand.clause(
                        &mut self.shapes,
                        Some(("badkey", tag_type)),
                        ExprKind::ErlangMatchRaise {
                            exception: MatchException::ExplicitMapKey,
                            value: Box::new(operand.expression(ty, ExprKind::Tuple(pair))),
                            origin: origin.clone(),
                        },
                    ));
                }
                if possible(self, "badbool") && key.is_atom() {
                    handled.push("badbool");
                    clauses.push(operand.clause(
                        &mut self.shapes,
                        Some(("badbool", tag_type)),
                        ExprKind::BadBoolean {
                            operation: Box::new(operand.value(*key, Some(1))),
                            value: Box::new(operand.value(*term, Some(2))),
                            origin: origin.clone(),
                        },
                    ));
                }
            }
            _ => (),
        }
        handled
    }

    fn dynamic_bad_arity(
        &mut self,
        operand: &ErrorOperand<'_>,
        tag_type: Type,
        payload: Type,
    ) -> Option<CaseClause> {
        if let Some(Shape::Tuple(pair)) = self.shapes.get(payload)
            && let [function, args] = pair.as_slice()
            && self
                .shapes
                .alternatives(function)
                .iter()
                .all(|&ty| self.shapes.function_arity(ty).is_some())
            && self.shapes.is_list_domain(*args)
        {
            let origin = self.source_origin();
            return Some(operand.clause(
                &mut self.shapes,
                Some(("badarity", tag_type)),
                ExprKind::ErlangMatchRaise {
                    exception: MatchException::BadArity,
                    value: Box::new(operand.value(payload, Some(1))),
                    origin,
                },
            ));
        }
        None
    }
}
