//! Lower comprehension generators, filters and their terminal expression.
use super::*;
use crate::analysis::Capability;

impl Analyzer<'_> {
    pub(super) fn comprehension_steps(
        &mut self,
        steps: &[ForStep],
        result: &ForTerminal<'_>,
        caller: &FunctionId,
        scope: &[(u32, Type)],
        outer_source: Option<TypedExpr>,
    ) -> Result<(Option<Type>, TypedExpr), Diagnostic> {
        let Some((step, remaining)) = steps.split_first() else {
            return match result {
                ForTerminal::Yield { body, unique } => {
                    let value = self.expression(body, caller, scope)?;
                    if *unique && !self.shapes.has_exact_hash(value.ty) {
                        return Err(self.reject(
                            "EXN-TYPE-UNRESOLVED",
                            "for uniq requires a result with native exact hashing",
                            &value.span,
                        ));
                    }
                    Ok((
                        Some(value.ty),
                        flow(
                            body,
                            ExprKind::ForYield {
                                value: Box::new(value),
                                unique: *unique,
                            },
                        ),
                    ))
                }
                ForTerminal::Reduce {
                    origin,
                    ty,
                    clauses,
                } => {
                    let (layout, body) = self.reduce_step(origin, *ty, clauses, caller, scope)?;
                    Ok((Some(layout), body))
                }
            };
        };
        match step {
            ForStep::Filter {
                check_truth,
                value:
                    assignment @ Expr {
                        node: Node::Assignment { pattern, value },
                        ..
                    },
            } => {
                self.record_capability(Capability::PATTERN_ASSIGNMENT, "comprehension filter");
                let value = self.expression(value, caller, scope)?;
                let subject = Subject {
                    index: 0,
                    ty: value.ty,
                    steps: Vec::new(),
                };
                let mut plan = PatternPlan::default();
                let mut clauses = Vec::new();
                let mut element = None;
                let mut exhaustive = false;
                if self.pattern(
                    pattern,
                    &subject,
                    &mut plan,
                    PatternScope {
                        caller,
                        outer: scope,
                    },
                )? {
                    let scope = plan.scope(scope);
                    let (output, body) =
                        self.comprehension_steps(remaining, result, caller, &scope, None)?;
                    element = output;
                    exhaustive = plan.checks.is_empty();
                    let filtered = if *check_truth {
                        let condition = subject.expression(&assignment.id, &assignment.span);
                        flow(
                            assignment,
                            ExprKind::ForFilter {
                                condition: Box::new(condition),
                                body: Box::new(body),
                            },
                        )
                    } else {
                        body
                    };
                    clauses.push(plan.clause(Vec::new(), filtered));
                }
                let (_, matched) = self.case_expression(
                    vec![value],
                    clauses,
                    exhaustive,
                    MatchFailure::Assignment(None),
                );
                Ok((element, flow(assignment, matched)))
            }
            ForStep::Filter { value, check_truth } => {
                let condition = self.expression(value, caller, scope)?;
                let (element, body) =
                    self.comprehension_steps(remaining, result, caller, scope, None)?;
                let kind = if *check_truth {
                    ExprKind::ForFilter {
                        condition: Box::new(condition),
                        body: Box::new(body),
                    }
                } else {
                    ExprKind::Block(vec![condition, body])
                };
                Ok((element, flow(value, kind)))
            }
            ForStep::Generator {
                binary,
                pattern,
                guards,
                value,
            } => {
                let initial = match (result, outer_source.as_ref()) {
                    (ForTerminal::Reduce { ty, .. }, Some(_)) => Some(*ty),
                    _ => None,
                };
                let source = match outer_source {
                    Some(source) => source,
                    None => self.expression(value, caller, scope)?,
                };
                // A raising generator has no enumerable value. Keep the expression
                // so its effects and failure run in order. ETS lookups can make
                // this path reachable on a later layout inference pass.
                if source.diverges() {
                    return Ok((None, source));
                }
                let mut source = if *binary {
                    IterationSource::direct(source)
                } else {
                    let consumer = if initial.is_some() {
                        ReductionConsumer::ForReduce
                    } else {
                        ReductionConsumer::Ordinary
                    };
                    self.delegated_enumerable(source, consumer)?
                };
                let (domain, element) = if *binary {
                    self.bit_generator(&source.source, pattern, caller, scope)?
                } else {
                    self.generator_domain(&source.source)?
                };
                let Some(ty) = element else {
                    if let Some(initial) = initial {
                        self.finish_enumerable_reduction(
                            &mut source,
                            ReductionResult::Done(initial),
                        )?;
                    }
                    return Ok((None, source.traverse(self.shapes.atom("nil"), domain, None)));
                };
                let subject = Subject {
                    index: 0,
                    ty,
                    steps: Vec::new(),
                };
                let mut plan = PatternPlan::default();
                if !self.pattern(
                    pattern,
                    &subject,
                    &mut plan,
                    PatternScope {
                        caller,
                        outer: scope,
                    },
                )? || !self.refine_guard(guards, &mut plan)
                {
                    if let Some(initial) = initial {
                        self.finish_enumerable_reduction(
                            &mut source,
                            ReductionResult::Done(initial),
                        )?;
                    }
                    return Ok((None, source.traverse(self.shapes.atom("nil"), domain, None)));
                }
                let scope = plan.scope(scope);
                let guards = self.collection_items(guards, caller, &scope)?;
                let exhaustive = plan.checks.is_empty() && guards.is_empty();
                let (element, body) =
                    self.comprehension_steps(remaining, result, caller, &scope, None)?;
                let item = TypedExpr {
                    id: format!("{}.item", value.id),
                    span: value.span.clone(),
                    ty,
                    kind: ExprKind::ForItem {
                        bit_frame: *binary,
                        preserve: false,
                    },
                };
                let (_, matched) = self.case_expression(
                    vec![item],
                    vec![plan.clause(guards, body)],
                    exhaustive,
                    MatchFailure::Comprehension,
                );
                if let Some(accumulator) = initial.map(|initial| element.unwrap_or(initial)) {
                    self.finish_enumerable_reduction(
                        &mut source,
                        ReductionResult::Done(accumulator),
                    )?;
                }
                Ok((
                    element,
                    source.traverse(self.shapes.atom("nil"), domain, Some(flow(value, matched))),
                ))
            }
        }
    }
}
