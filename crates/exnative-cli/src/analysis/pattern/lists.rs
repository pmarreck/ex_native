use super::{
    Analyzer, ConsPatternMember, Diagnostic, MatchCheck, MatchStep, Pattern, PatternPlan,
    PatternScope, Shape, Span, Subject,
};

impl Analyzer<'_> {
    // A list pattern uses the common storage layout. For an atom
    // binding from a literal subject, the selected position also gives
    // us the exact alternatives. Only root prefixes index that list.
    pub(super) fn refine_list_atoms(&self, subjects: &[super::TypedExpr], plan: &mut PatternPlan) {
        use super::ExprKind;
        if plan.bindings.is_empty()
            || !subjects
                .iter()
                .any(|v| matches!(v.kind, ExprKind::List { .. }))
        {
            return;
        }
        let roots = plan
            .checks
            .iter()
            .filter_map(|check| {
                let MatchCheck::ListPrefix { id, value, .. } = check else {
                    return None;
                };
                let ExprKind::CaseValue { subject, steps } = &value.kind else {
                    return None;
                };
                let ExprKind::List { items, tail: None } = &subjects.get(*subject)?.kind else {
                    return None;
                };
                steps.is_empty().then_some((*id, items))
            })
            .collect::<std::collections::BTreeMap<_, _>>();
        for (binding, _) in plan.bindings.values_mut() {
            if let [MatchStep::ListItem { prefix, index }] = binding.steps.as_slice()
                && binding.ty.is_atom()
                && let Some(item) = roots.get(prefix).and_then(|items| items.get(*index))
                && self.shapes.exact_atoms(item.ty).is_some()
            {
                binding.ty = item.ty;
            }
        }
    }

    pub(super) fn list_pattern(
        &mut self,
        items: &[Pattern],
        tail: Option<&Pattern>,
        span: &Span,
        subject: &Subject,
        plan: &mut PatternPlan,
        scope: PatternScope<'_>,
    ) -> Result<bool, Diagnostic> {
        if let Some(tail) = tail
            && !items.is_empty()
            && self.shapes.alternatives(&subject.ty).iter().any(|&member| {
                matches!(
                    self.shapes.get(member),
                    Some(
                        Shape::ImproperCons { .. }
                            | Shape::ImproperList { .. }
                            | Shape::RecursiveList(_)
                    )
                )
            })
        {
            return self.cons_pattern(items, tail, span, subject, plan, scope);
        }
        let members: Vec<_> = self
            .shapes
            .alternatives(&subject.ty)
            .iter()
            .copied()
            .enumerate()
            .filter_map(|(index, ty)| {
                let element = if items.is_empty()
                    && matches!(self.shapes.get(ty), Some(Shape::RecursiveList(_)))
                {
                    None
                } else {
                    self.shapes.list_element(ty)?
                };
                (items.is_empty() || element.is_some()).then_some((index, ty, element))
            })
            .collect();
        let project_fields = members.len() > 1;
        let prefix = plan.slot();
        let mut field_layouts = None;
        let (element, tail_type) = match members.as_slice() {
            [] => return Ok(false),
            [(_, ty, element)] => {
                let narrowed = self
                    .narrow_subject(subject, plan, span, |candidate, shapes| {
                        shapes.same_repr(candidate, *ty)
                    })
                    .expect("one matching list representation");
                plan.checks.push(MatchCheck::ListPrefix {
                    value: narrowed.expression("list-pattern-prefix", span),
                    id: prefix,
                    len: items.len(),
                    exact: tail.is_none(),
                });
                let tail_type =
                    if let Some(Shape::ListPrefix { element, facts }) = self.shapes.get(*ty) {
                        let (element, facts) = (*element, facts.clone());
                        let Some(fields) = (0..items.len())
                            .map(|index| facts.field(index))
                            .collect::<Option<Vec<_>>>()
                        else {
                            return Ok(false);
                        };
                        field_layouts = Some(fields);
                        self.shapes.list_layout(element, facts.after(items.len()))
                    } else {
                        *ty
                    };
                (*element, tail_type)
            }
            _ => {
                let element = (!items.is_empty()).then(|| {
                    self.shapes
                        .union(members.iter().filter_map(|(_, _, ty)| *ty))
                });
                let tail_type = self.shapes.union(members.iter().map(|(_, ty, _)| *ty));
                plan.checks.push(MatchCheck::ListFields {
                    value: subject.expression("list-pattern-prefix", span),
                    members,
                    element,
                    tail: tail_type,
                    id: prefix,
                    len: items.len(),
                    exact: tail.is_none(),
                });
                self.record_capability("list-pattern-union", "list prefix projection");
                (element, tail_type)
            }
        };
        if let Some(ty) = element {
            for (index, item) in items.iter().enumerate() {
                let step = if project_fields {
                    MatchStep::ListField { prefix, index }
                } else {
                    MatchStep::ListItem { prefix, index }
                };
                let mut field = Subject {
                    index: subject.index,
                    ty,
                    steps: vec![step],
                };
                if let Some(fields) = &field_layouts {
                    let layout = fields[index];
                    field = self
                        .narrow_subject(&field, plan, span, |candidate, shapes| {
                            shapes.overlaps(layout, candidate)
                        })
                        .expect("list facts agree with their storage type");
                }
                if !self.pattern(item, &field, plan, scope)? {
                    return Ok(false);
                }
            }
        }
        if let Some(tail) = tail {
            let rest = Subject {
                index: subject.index,
                ty: tail_type,
                steps: vec![MatchStep::ListTail { prefix }],
            };
            return self.pattern(tail, &rest, plan, scope);
        }
        Ok(true)
    }

    pub(super) fn cons_pattern(
        &mut self,
        items: &[Pattern],
        tail_pattern: &Pattern,
        span: &Span,
        subject: &Subject,
        plan: &mut PatternPlan,
        scope: PatternScope<'_>,
    ) -> Result<bool, Diagnostic> {
        let count = items.len();
        let alternatives = self.shapes.alternatives(&subject.ty).to_vec();
        let mut members = Vec::new();
        for (index, layout) in alternatives.into_iter().enumerate() {
            let (heads, tail) = if let Some(element) = self.shapes.list_element(layout).flatten() {
                let tail = if let Some(Shape::ListPrefix { facts, .. }) = self.shapes.get(layout) {
                    let remaining = facts.after(count);
                    if facts.field(count - 1).is_none() {
                        continue;
                    }
                    self.shapes.list_layout(element, remaining)
                } else {
                    layout
                };
                (vec![element; count], tail)
            } else if let Some(Shape::ImproperList { item, terminal }) = self.shapes.get(layout) {
                let items = vec![*item; count];
                let tail = self.shapes.union([layout, *terminal]);
                (items, tail)
            } else if let Some(&Shape::RecursiveList(leaf)) = self.shapes.get(layout) {
                // Each item is a leaf or a nested list of the same layout.
                let item = self.shapes.union([leaf, layout]);
                (vec![item; count], layout)
            } else {
                let mut tail = layout;
                let mut heads = Vec::new();
                while heads.len() < count {
                    let Some(Shape::ImproperCons { head, tail: next }) = self.shapes.get(tail)
                    else {
                        break;
                    };
                    heads.push(*head);
                    tail = *next;
                }
                if heads.len() != count {
                    continue;
                }
                (heads, tail)
            };
            members.push(ConsPatternMember {
                index,
                layout,
                heads,
                tail,
            });
        }
        if members.is_empty() {
            return Ok(false);
        }

        let mut output: Vec<_> = (0..count)
            .map(|index| {
                self.shapes
                    .union(members.iter().map(|member| member.heads[index]))
            })
            .collect();
        output.push(self.shapes.union(members.iter().map(|member| member.tail)));
        let id = plan.slot();
        plan.checks.push(MatchCheck::ConsFields {
            value: subject.expression("cons-pattern-prefix", span),
            members,
            output: output.clone(),
            id,
        });

        for (index, (pattern, ty)) in items.iter().chain([tail_pattern]).zip(output).enumerate() {
            let field = Subject {
                index: subject.index,
                ty,
                steps: vec![MatchStep::TupleFields(id), MatchStep::Field(index)],
            };
            if !self.pattern(pattern, &field, plan, scope)? {
                return Ok(false);
            }
        }
        Ok(true)
    }
}
