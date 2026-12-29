use super::coverage::{alias_layout, alias_tuple_tag};
use super::{
    Analyzer, Diagnostic, Expr, ExprKind, MatchCheck, MatchStep, Pattern, PatternNode, PatternPlan,
    PatternScope, Shape, Shapes, Span, Subject, Type, TypedExpr, guard_may_succeed, pattern_atom,
};
use crate::analysis::Capability;

impl Analyzer<'_> {
    // Prefix facts describe individual values before the list joins
    // their storage. Two tuple shapes with different singleton atoms
    // can share the same representation. Test the stored alternative
    // here and leave literal checks to the nested pattern.
    pub(super) fn narrow_list_field(
        &mut self,
        field: &Subject,
        layout: Type,
        plan: &mut PatternPlan,
        span: &Span,
    ) -> Subject {
        self.narrow_subject(field, plan, span, |candidate, shapes| {
            if candidate.is_atom() {
                shapes.overlaps(layout, candidate)
            } else {
                shapes.contains_repr(shapes.alternatives(&layout), candidate)
            }
        })
        .expect("list facts agree with their storage type")
    }

    pub(super) fn pattern(
        &mut self,
        pattern: &Pattern,
        subject: &Subject,
        plan: &mut PatternPlan,
        scope: PatternScope<'_>,
    ) -> Result<bool, Diagnostic> {
        let PatternScope { caller, outer } = scope;
        let span = &pattern.span;
        match &pattern.node {
            PatternNode::AtomOnly { pattern } => {
                let Some(atom) = self.narrow_subject(subject, plan, span, |ty, _| ty.is_atom())
                else {
                    return Ok(false);
                };
                return self.pattern(pattern, &atom, plan, scope);
            }
            PatternNode::Alias { left, right } => {
                let Some(subject) = self.narrow_subject(subject, plan, span, |ty, shapes| {
                    // Both sides bind the same term. Narrow its tuple alternatives
                    // before binding a variable on either side of the alias.
                    alias_layout(pattern, ty, shapes)
                        && alias_tuple_tag(pattern, subject.ty, ty, shapes)
                }) else {
                    return Ok(false);
                };
                return Ok(self.pattern(left, &subject, plan, scope)?
                    && self.pattern(right, &subject, plan, scope)?);
            }
            PatternNode::Wildcard => {}
            PatternNode::Variable {
                version: Some(version),
            } => {
                if let Some((previous, _)) = plan.bindings.get(version) {
                    if !self.shapes.may_match_exactly(previous.ty, subject.ty) {
                        return Ok(false);
                    }
                    let expected = previous.expression("repeated pattern variable", span);
                    plan.exact(subject, expected, span);
                } else {
                    plan.bindings
                        .insert(*version, (subject.clone(), span.clone()));
                }
            }
            PatternNode::Pin {
                version: Some(version),
            } => {
                let expected = self.pin(*version, outer, span)?;
                if !self.shapes.may_match_exactly(expected.ty, subject.ty) {
                    return Ok(false);
                }
                plan.exact(subject, expected, span);
            }
            PatternNode::Literal { value } => {
                let literal = self.expression(value, caller, outer)?;
                // The current analysis pass may have seen only a subset of
                // incoming atom values. Retain the runtime literal test for
                // every compatible layout, including a broader later pass.
                if !self.shapes.alternatives(&subject.ty).iter().any(|&member| {
                    self.shapes
                        .alternatives(&literal.ty)
                        .iter()
                        .any(|&value| self.shapes.same_repr(member, value))
                }) {
                    return Ok(false);
                }
                plan.exact(subject, literal, span);
            }
            PatternNode::Tuple { items } => {
                let Some((fields, tag_proven)) =
                    self.tuple_items(subject, plan, span, items, outer)
                else {
                    return Ok(false);
                };
                for (index, (item, field)) in items.iter().zip(fields).enumerate() {
                    if index == 0 && tag_proven {
                        continue;
                    }
                    if !self.pattern(item, &field, plan, scope)? {
                        return Ok(false);
                    }
                }
            }
            PatternNode::Segments { segments } => {
                return self.bit_pattern(segments, span, subject, plan, scope);
            }
            PatternNode::List { items, tail } => {
                // A fixed-length pattern is a cons prefix with an explicit
                // empty tail. Recursive items can themselves be lists, so
                // project each head as a leaf-or-list union, never flatten it.
                if !items.is_empty()
                    && tail.is_none()
                    && self
                        .shapes
                        .alternatives(&subject.ty)
                        .iter()
                        .any(|&ty| matches!(self.shapes.get(ty), Some(Shape::RecursiveList(_))))
                {
                    let empty = Pattern {
                        span: span.clone(),
                        node: PatternNode::List {
                            items: Vec::new(),
                            tail: None,
                        },
                    };
                    return self.cons_pattern(items, &empty, span, subject, plan, scope);
                }
                return self.list_pattern(items, tail.as_deref(), span, subject, plan, scope);
            }
            PatternNode::Variable { version: None } | PatternNode::Pin { version: None } => {
                return Err(self.reject(
                    "EXN-PATTERN",
                    "pattern binding has no visible version",
                    span,
                ));
            }
            PatternNode::Fields { entries } => {
                return self.field_pattern(entries, span, subject, plan, scope);
            }
            PatternNode::Unsupported { description } => {
                return Err(self.reject(
                    "EXN-PATTERN",
                    format!("{description} has no native lowering in this milestone"),
                    span,
                ));
            }
        }
        Ok(true)
    }

    fn tuple_items(
        &mut self,
        subject: &Subject,
        plan: &mut PatternPlan,
        span: &Span,
        items: &[Pattern],
        outer: &[(u32, Type)],
    ) -> Option<(Vec<Subject>, bool)> {
        let arity = items.len();
        let tag = items.first().and_then(pattern_atom);
        // Discard incompatible tuple alternatives before joining their fields.
        // A reference pin cannot select the payload of an atom-tagged message.
        let pinned: Vec<_> = items
            .iter()
            .enumerate()
            .filter_map(|(index, item)| {
                let PatternNode::Pin {
                    version: Some(version),
                } = &item.node
                else {
                    return None;
                };
                outer
                    .iter()
                    .find_map(|(key, ty)| (key == version).then_some((index, *ty)))
            })
            .collect();
        let accepts = |ty, shapes: &Shapes| {
            matches!(shapes.get(ty), Some(Shape::Tuple(fields)) if fields.len() == arity
                && items.iter().zip(fields).all(|(pattern, field)| {
                    // Filter incompatible alternatives before joining sibling
                    // fields. For example, a pattern for {exception, stack}
                    // cannot take its stack from {reason, call_context}.
                    shapes.alternatives(field).iter().any(|&ty| {
                        alias_layout(pattern, ty, shapes) && alias_tuple_tag(pattern, *field, ty, shapes)
                    })
                })
                && pinned.iter().all(|&(index, expected)| shapes.may_match_exactly(expected, fields[index])))
                && tag.is_none_or(|tag| shapes.may_have_tuple_tag(subject.ty, ty, tag))
        };
        let members: Vec<_> = self
            .shapes
            .alternatives(&subject.ty)
            .iter()
            .copied()
            .enumerate()
            .filter(|&(_, ty)| accepts(ty, &self.shapes))
            .filter_map(|(index, ty)| {
                let Some(Shape::Tuple(fields)) = self.shapes.get(ty) else {
                    return None;
                };
                Some((index, fields.clone()))
            })
            .collect();
        let tag_proven = tag.is_some_and(|tag| {
            let alternatives = self.shapes.alternatives(&subject.ty);
            members.iter().all(|(index, _)| {
                self.shapes
                    .tuple_tags_covered(subject.ty, alternatives[*index], &[tag])
            })
        });
        let (steps, fields) = match members.as_slice() {
            [] => return None,
            [(_, fields)] => {
                let narrowed = self
                    .narrow_subject(subject, plan, span, accepts)
                    .expect("one matching tuple representation");
                (narrowed.steps, fields.clone())
            }
            _ => {
                // Only the full set of alternatives has the recursive projection.
                // A root receive still records that result in the mailbox.
                let recursive = if members.len() == self.shapes.alternatives(&subject.ty).len() {
                    self.shapes.recursive_tuple_field(subject.ty)
                } else {
                    None
                };
                let output: Vec<_> = (0..arity)
                    .map(|field| {
                        let body = match recursive {
                            Some((index, slot)) if field == index => slot,
                            _ => self
                                .shapes
                                .union(members.iter().map(|(_, types)| types[field])),
                        };
                        if plan.receive
                            && subject.steps.is_empty()
                            && pinned.is_empty()
                            && tag.is_none()
                        {
                            self.shapes.message_field(arity, field, body)
                        } else {
                            body
                        }
                    })
                    .collect();
                let id = plan.slot();
                plan.checks.push(MatchCheck::TupleFields {
                    value: subject.expression("tuple-pattern-subject", span),
                    members,
                    output: output.clone(),
                    id,
                });
                self.record_capability(Capability::TUPLE_PATTERN_UNION, "tuple projection");
                (vec![MatchStep::TupleFields(id)], output)
            }
        };
        Some((
            fields
                .into_iter()
                .enumerate()
                .map(|(index, ty)| {
                    let mut steps = steps.clone();
                    steps.push(MatchStep::Field(index));
                    Subject {
                        index: subject.index,
                        ty,
                        steps,
                    }
                })
                .collect(),
            tag_proven,
        ))
    }

    pub(super) fn narrow_subject(
        &mut self,
        subject: &Subject,
        plan: &mut PatternPlan,
        span: &Span,
        accepts: impl Fn(Type, &Shapes) -> bool,
    ) -> Option<Subject> {
        let Some(Shape::Union(members)) = self.shapes.get(subject.ty) else {
            return accepts(subject.ty, &self.shapes).then(|| subject.clone());
        };
        let eligible: Vec<_> = members
            .iter()
            .copied()
            .enumerate()
            .filter(|(_, ty)| accepts(*ty, &self.shapes))
            .collect();
        if eligible.is_empty() {
            return None;
        }
        if eligible.len() == members.len() {
            return Some(subject.clone());
        }
        let id = plan.slot();
        let value = subject.expression("pattern-variant", span);
        let (ty, step) = match eligible.as_slice() {
            [(member, ty)] => {
                plan.checks.push(MatchCheck::Variant {
                    value,
                    member: *member,
                    id,
                });
                (*ty, MatchStep::Variant(id))
            }
            _ => {
                let output = self
                    .shapes
                    .restrict_union(subject.ty, eligible.iter().map(|(_, ty)| *ty).collect());
                plan.checks.push(MatchCheck::Variants {
                    value,
                    members: eligible,
                    output,
                    id,
                });
                (output, MatchStep::Variants(id))
            }
        };
        Some(Subject {
            index: subject.index,
            ty,
            steps: vec![step],
        })
    }

    pub(in crate::analysis) fn narrow_list_item(
        &mut self,
        item: TypedExpr,
        layout: Type,
        checks: &mut Vec<MatchCheck>,
        next_slot: &mut usize,
    ) -> TypedExpr {
        if layout.canonical_key() == item.ty.canonical_key() {
            return item;
        }
        let ExprKind::CaseValue { subject, steps } = item.kind else {
            unreachable!("a list prefix item comes from the matched list");
        };
        let field = Subject {
            index: subject,
            ty: item.ty,
            steps,
        };
        let mut plan = PatternPlan {
            next_slot: *next_slot,
            ..PatternPlan::default()
        };
        let narrowed = self.narrow_list_field(&field, layout, &mut plan, &item.span);
        *next_slot = plan.next_slot;
        checks.extend(plan.checks);
        narrowed.expression(&item.id, &item.span)
    }

    pub(super) fn refine_guard(&mut self, guards: &[Expr], plan: &mut PatternPlan) -> bool {
        let Some(first) = guards.first() else {
            return true;
        };
        let versions: Vec<_> = plan.bindings.keys().copied().collect();
        for version in versions {
            let (subject, span) = plan.bindings[&version].clone();
            let Some(narrowed) = self.narrow_subject(&subject, plan, &first.span, |ty, shapes| {
                guards
                    .iter()
                    .any(|guard| guard_may_succeed(guard, version, ty, shapes))
            }) else {
                return false;
            };
            plan.bindings.insert(version, (narrowed, span));
        }
        true
    }

    pub(super) fn pin(
        &self,
        version: u32,
        outer: &[(u32, Type)],
        span: &Span,
    ) -> Result<TypedExpr, Diagnostic> {
        let ty = outer
            .iter()
            .find_map(|(key, ty)| (*key == version).then_some(*ty))
            .ok_or_else(|| self.reject("EXN-PATTERN", "pin requires a visible binding", span))?;
        Ok(TypedExpr {
            id: format!("pin.{version}"),
            span: span.clone(),
            ty,
            kind: ExprKind::Variable(version),
        })
    }
}
