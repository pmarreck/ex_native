use super::{
    Analyzer, ExprKind, FunctionId, MatchFailure, PatternPlan, PatternScope, Subject, Type,
    TypedExpr, WithFailureFrames,
};
use crate::analysis::Capability;
use crate::diagnostic::{Diagnostic, Span};
use crate::wire::{Clause, Expr, Node, Pattern, WithStep};

enum Step<'a> {
    Match {
        pattern: &'a Pattern,
        guards: Option<&'a [Expr]>,
        value: &'a Expr,
        origin: Option<&'a Span>,
    },
    Effect(&'a Expr),
}

struct Sequence<'a> {
    success: Option<&'a Expr>,
    otherwise: Option<&'a [Clause]>,
    caller: &'a FunctionId,
    outer: &'a [(u32, Type)],
    with_span: Option<&'a Span>,
    failure_frames: Option<WithFailureFrames>,
}

impl Analyzer<'_> {
    pub(in crate::analysis) fn with_expression(
        &mut self,
        expression: &Expr,
        caller: &FunctionId,
        outer: &[(u32, Type)],
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let Node::With {
            steps,
            success,
            otherwise,
            failure_frame,
        } = &expression.node
        else {
            unreachable!("with lowering requires a with form");
        };
        let failure_frames = failure_frame.as_ref().map(|frame| {
            let origin = self.stack_origin();
            let identity = |name, arity| FunctionId::new(&origin.module, name, arity);
            WithFailureFrames {
                helper: identity(frame.name.as_str(), frame.arity),
                caller: frame
                    .caller
                    .as_ref()
                    .map(|caller| identity(caller.name.as_str(), caller.arity)),
            }
        });
        self.record_capability(Capability::WITH, "with");
        let context = Sequence {
            success: Some(success),
            otherwise: otherwise.as_deref(),
            caller,
            outer,
            with_span: Some(&expression.span),
            failure_frames,
        };
        let steps: Vec<_> = steps
            .iter()
            .map(|step| match step {
                WithStep::Generator {
                    pattern,
                    guards,
                    value,
                } => Step::Match {
                    pattern,
                    guards: Some(guards),
                    value,
                    origin: None,
                },
                WithStep::Assignment {
                    pattern,
                    value,
                    span,
                } => Step::Match {
                    pattern,
                    guards: None,
                    value,
                    origin: span.as_ref(),
                },
                WithStep::Effect { value } => Step::Effect(value),
            })
            .collect();
        let body = self.match_sequence(&steps, &context, outer, None)?;
        Ok((body.ty, body.kind))
    }

    pub(in crate::analysis) fn binding_block(
        &mut self,
        items: &[Expr],
        caller: &FunctionId,
        outer: &[(u32, Type)],
    ) -> Result<(Type, ExprKind), Diagnostic> {
        self.record_capability(Capability::PATTERN_ASSIGNMENT, "=");
        let context = Sequence {
            success: None,
            otherwise: None,
            caller,
            outer,
            with_span: None,
            failure_frames: None,
        };
        let steps: Vec<_> = items
            .iter()
            .map(|item| match &item.node {
                Node::Assignment { pattern, value } => Step::Match {
                    pattern,
                    guards: None,
                    value,
                    origin: Some(&item.span),
                },
                _ => Step::Effect(item),
            })
            .collect();
        let body = self.match_sequence(&steps, &context, outer, None)?;
        // A match and the items of a block keep their own places.
        if body.diverges() && !matches!(body.kind, ExprKind::Block(_) | ExprKind::Case { .. }) {
            // Its error names its own place, not that of the block.
            return Ok((body.ty, ExprKind::Block(vec![body])));
        }
        Ok((body.ty, body.kind))
    }

    fn match_sequence(
        &mut self,
        steps: &[Step<'_>],
        context: &Sequence<'_>,
        scope: &[(u32, Type)],
        _previous: Option<&TypedExpr>,
    ) -> Result<TypedExpr, Diagnostic> {
        let Some((step, remaining)) = steps.split_first() else {
            let success = context
                .success
                .expect("a match sequence has a final expression");
            return self.expression(success, context.caller, scope);
        };
        let final_step = context.success.is_none() && remaining.is_empty();
        let (pattern, guards, rhs, generator, origin) = match step {
            Step::Match {
                pattern,
                guards,
                value,
                origin,
            } => (
                *pattern,
                guards.unwrap_or_default(),
                *value,
                guards.is_some(),
                *origin,
            ),
            Step::Effect(value) => {
                let effect = self.expression(value, context.caller, scope)?;
                // Steps after one that always raises never run.
                if final_step {
                    return Ok(effect);
                }
                if effect.diverges() {
                    return Ok(self.before_rest(effect));
                }
                let next = self.match_sequence(remaining, context, scope, Some(&effect))?;
                return Ok(TypedExpr {
                    id: value.id.clone(),
                    span: value.span.clone(),
                    ty: next.ty,
                    kind: ExprKind::Block(vec![effect, next]),
                });
            }
        };
        let value = self.expression(rhs, context.caller, scope)?;
        if value.diverges() {
            // The value of `name = call()` at the end is that of the call.
            let last =
                final_step && matches!(pattern.node, crate::wire::PatternNode::Variable { .. });
            return Ok(if last { value } else { self.before_rest(value) });
        }
        let subject = Subject {
            index: 0,
            // Refine the binding only. Changing a call expression itself
            // would contradict the return type of the shared callee.
            ty: self.configured_keyword_type(&value).unwrap_or(value.ty),
            steps: Vec::new(),
        };
        let mut plan = PatternPlan::default();
        let mut clauses = Vec::new();
        let mut exhaustive = false;
        if self.pattern(
            pattern,
            &subject,
            &mut plan,
            PatternScope {
                caller: context.caller,
                outer: scope,
            },
        )? && self.refine_guard(guards, &mut plan)
        {
            let scope = plan.scope(scope);
            let guards = self.collection_items(guards, context.caller, &scope)?;
            exhaustive = plan.checks.is_empty() && guards.is_empty();
            let next = if final_step {
                subject.expression(&format!("{}.matched", rhs.id), &rhs.span)
            } else {
                let versions = plan.bindings.iter().filter_map(|(version, (subject, _))| {
                    subject.steps.is_empty().then_some(*version)
                });
                let fields = plan.bindings.iter().map(|(version, (subject, _))| {
                    (*version, subject.index, subject.steps.as_slice())
                });
                // A successful literal true match licenses the same
                // receiver, function and arity for the remaining steps.
                // Restore the previous facts before this generator's
                // failure arm, including when lowering returns an error.
                let granted = super::export_capture::checked(rhs, &value).filter(|proof| {
                    super::pattern_atom(pattern) == Some("true")
                        && self
                            .stack
                            .last_mut()
                            .is_some_and(|frame| frame.exports.insert(proof.clone()))
                });
                // A PID bound directly by a successful start cannot be
                // one of the servers started later in the continuation.
                let started = if matches!(value.kind, ExprKind::GenServerStart(_))
                    && let crate::wire::PatternNode::Tuple { items } = &pattern.node
                    && let [tag, pid] = items.as_slice()
                    && super::pattern_atom(tag) == Some("ok")
                    && let crate::wire::PatternNode::Variable { version: Some(id) } = pid.node
                    && self
                        .stack
                        .last_mut()
                        .is_some_and(|frame| frame.started_servers.insert(id))
                {
                    Some(id)
                } else {
                    None
                };
                let continuation = self.with_pair_fields(
                    fields,
                    &plan.checks,
                    &value,
                    #[cfg(feature = "independent")]
                    _previous.map(|e| (e, rhs)),
                    |analyzer| {
                        analyzer.configuration_scope(versions, &value, |analyzer| {
                            analyzer.inspection_scope(pattern, &value, |analyzer| {
                                analyzer.trace_binding(pattern, &value, |analyzer| {
                                    analyzer.with_registry_spec(pattern, &value, |analyzer| {
                                        analyzer.match_sequence(remaining, context, &scope, None)
                                    })
                                })
                            })
                        })
                    },
                );
                if let Some(id) = started {
                    self.stack
                        .last_mut()
                        .expect("active function")
                        .started_servers
                        .remove(&id);
                }
                if let Some(proof) = granted {
                    self.stack
                        .last_mut()
                        .expect("active function")
                        .exports
                        .remove(&proof);
                }
                continuation?
            };
            clauses.push(plan.clause(guards, next));
        } else {
            self.note_impossible(&rhs.id);
        }
        if generator && !exhaustive {
            let failed = subject.expression(&format!("{}.failed", rhs.id), &rhs.span);
            let result = if let Some(otherwise) = context.otherwise {
                let (ty, kind) = self.match_clauses(
                    vec![failed],
                    otherwise,
                    context.caller,
                    context.outer,
                    MatchFailure::WithElse(context.failure_frames.clone().map(Box::new)),
                )?;
                TypedExpr {
                    id: format!("{}.else", rhs.id),
                    span: context.with_span.unwrap_or(&rhs.span).clone(),
                    ty,
                    kind,
                }
            } else {
                failed
            };
            clauses.push(PatternPlan::default().clause(Vec::new(), result));
            exhaustive = true;
        }
        let failure = if generator
            && context.otherwise.is_none()
            && guards.is_empty()
            && clauses.len() == 2
            && let Some(types) = self.unmatched_pairs(pattern, &value)
        {
            MatchFailure::WithPassthrough(types)
        } else if generator {
            MatchFailure::WithElse(None)
        } else {
            MatchFailure::Assignment(origin.cloned())
        };
        let (ty, kind) = self.case_expression(vec![value], clauses, exhaustive, failure);
        Ok(TypedExpr {
            id: format!("{}.match", rhs.id),
            span: rhs.span.clone(),
            ty,
            kind,
        })
    }

    // In `with {:ok, _} <- helper()`, only the helper's other results
    // pass through unchanged. Inspect direct return leaves before their
    // fields have been joined. Keep the ordinary check when a leaf is
    // unknown, or a pattern can reject a matching tag for another reason.
    fn unmatched_pairs(&self, pattern: &Pattern, value: &TypedExpr) -> Option<Box<[Type]>> {
        use crate::wire::PatternNode;
        let PatternNode::Tuple { items } = &pattern.node else {
            return None;
        };
        let [first, second] = items.as_slice() else {
            return None;
        };
        let PatternNode::Literal { value: tag } = &first.node else {
            return None;
        };
        let Node::Atom {
            value: expected, ..
        } = &tag.node
        else {
            return None;
        };
        if !matches!(
            second.node,
            PatternNode::Wildcard | PatternNode::Variable { .. }
        ) {
            return None;
        }
        let ExprKind::Call(id, _) = &value.kind else {
            return None;
        };
        let body = &self.lowered.get(id)?.body;
        let other = std::cell::RefCell::new(Vec::new());
        let known = body.ends_without_value(&|leaf| {
            let ExprKind::Tuple(fields) = &leaf.kind else {
                return false;
            };
            let [tag, payload] = fields.as_slice() else {
                return false;
            };
            let ExprKind::Atom(name) = &tag.kind else {
                return false;
            };
            if name != expected {
                if !payload.ty.is_atom() {
                    return false;
                }
                other.borrow_mut().push(leaf.ty);
            }
            true
        });
        known.then(|| other.into_inner().into_boxed_slice())
    }
}
