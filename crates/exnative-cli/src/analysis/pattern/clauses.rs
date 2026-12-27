#[cfg(all(test, feature = "independent"))]
use super::CASE_VISITS;
use super::checks::independent_tuple_pattern;
use super::coverage::{case_pattern_covers, case_root_versions, clause_atoms, subject_layout};
use super::{
    Analyzer, BTreeSet, BooleanOp, CaseClause, Clause, ClauseChecks, ClausePatternChecks,
    Diagnostic, Expr, ExprKind, FunctionId, GuardFact, MatchFailure, MatchStep, PatternNode,
    PatternPlan, PatternScope, Subject, Type, TypedExpr, case_guard_result, export_capture,
    pattern_atom,
};

impl Analyzer<'_> {
    pub(in crate::analysis) fn case(
        &mut self,
        subject: &Expr,
        clauses: &[Clause],
        caller: &FunctionId,
        outer: &[(u32, Type)],
    ) -> Result<(Type, ExprKind), Diagnostic> {
        #[cfg(all(test, feature = "independent"))]
        CASE_VISITS.set(CASE_VISITS.get() + 1);
        let mut lowered = match self.table_existence(subject, clauses, caller, outer)? {
            Some(query) => query,
            None => self.expression(subject, caller, outer)?,
        };
        if let Some(result) = self.capture_export(subject, &mut lowered, clauses, caller, outer)? {
            return Ok(result);
        }
        let export = export_capture::checked(subject, &lowered);
        self.match_with_export(
            vec![lowered],
            clauses,
            caller,
            outer,
            MatchFailure::SourceCase,
            export,
        )
    }

    /// Whether a guard is true for every value its inputs' types allow:
    /// `true`, a type test that every alternative passes, or a conjunction
    /// of such guards, as Erlang writes `is_atom(M), is_list(A)`.
    fn statically_true(&self, guard: &TypedExpr) -> bool {
        match &guard.kind {
            ExprKind::Atom(atom) => atom == "true",
            ExprKind::TypePredicate(predicate, input)
                if matches!(input.kind, ExprKind::Variable(_)) =>
            {
                self.shapes
                    .alternatives(&input.ty)
                    .iter()
                    .all(|&ty| predicate.result_for(ty, &self.shapes) == Some(true))
            }
            ExprKind::ShortBoolean(BooleanOp::And, left, right) => {
                self.statically_true(left) && self.statically_true(right)
            }
            ExprKind::HasFunctionArity(input, arity)
                if matches!(input.kind, ExprKind::Variable(_)) =>
            {
                let ExprKind::Integer(arity) = arity.kind else {
                    return false;
                };
                let alternatives = self.shapes.alternatives(&input.ty);
                usize::try_from(arity).is_ok_and(|arity| {
                    alternatives
                        .iter()
                        .all(|&ty| self.shapes.function_arity(ty) == Some(arity))
                })
            }
            // One side decides. The right one does only if the left one
            // cannot raise, which would fail the guard.
            ExprKind::ShortBoolean(BooleanOp::Or, left, right)
                if self.statically_true(left)
                    || (matches!(&left.kind, ExprKind::TypePredicate(_, input)
                        if matches!(input.kind, ExprKind::Variable(_)))
                        && self.statically_true(right)) =>
            {
                true
            }
            // The alternatives may pass different tests. Restrict this
            // proof to total predicates on the very same variable.
            ExprKind::ShortBoolean(BooleanOp::Or, left, right) => {
                let (ExprKind::TypePredicate(a, x), ExprKind::TypePredicate(b, y)) =
                    (&left.kind, &right.kind)
                else {
                    return false;
                };
                matches!((&x.kind, &y.kind), (ExprKind::Variable(v), ExprKind::Variable(w)) if v == w)
                    && self.shapes.alternatives(&x.ty).iter().all(|&ty| {
                        a.result_for(ty, &self.shapes) == Some(true)
                            || b.result_for(ty, &self.shapes) == Some(true)
                    })
            }
            _ => false,
        }
    }

    pub(in crate::analysis) fn match_clauses(
        &mut self,
        subjects: Vec<TypedExpr>,
        clauses: &[Clause],
        caller: &FunctionId,
        outer: &[(u32, Type)],
        failure: MatchFailure,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        self.match_with_export(subjects, clauses, caller, outer, failure, None)
    }

    pub(super) fn match_with_export(
        &mut self,
        subjects: Vec<TypedExpr>,
        clauses: &[Clause],
        caller: &FunctionId,
        outer: &[(u32, Type)],
        mut failure: MatchFailure,
        export: Option<(u32, String, usize)>,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let pair_subjects = self.pair_subjects(&subjects);
        let roots: Vec<_> = subjects
            .iter()
            .enumerate()
            .map(|(index, subject)| Subject {
                index,
                ty: subject.ty,
                steps: Vec::new(),
            })
            .collect();
        let mut lowered = Vec::new();
        let mut exhaustive = false;
        // Only count clauses that survive lowering. An impossible
        // function-clause failure can otherwise feed a formatter's
        // own arguments back into the stack it is formatting.
        let mut uncovered = match (&failure, roots.as_slice()) {
            (MatchFailure::Function(..), [subject])
                if clauses.iter().any(|c| !c.guards.is_empty()) =>
            {
                Some(self.shapes.alternatives(&subject.ty).to_vec())
            }
            _ => None,
        };
        let mut remaining = match (&failure, roots.as_slice()) {
            (MatchFailure::Case | MatchFailure::SourceCase, [subject]) => {
                Some(self.shapes.alternatives(&subject.ty).to_vec())
            }
            _ => None,
        };
        // When the subject's atom alternative can only be certain atoms,
        // clauses that take all of them leave later clauses no atoms.
        let known_atoms = remaining
            .is_some()
            .then(|| self.known_atoms(&subjects[0]))
            .flatten();
        let subject_version = match subjects.first().map(|subject| &subject.kind) {
            Some(ExprKind::Variable(version)) => Some(*version),
            _ => None,
        };
        let mut covered_atoms = BTreeSet::new();
        match &failure {
            MatchFailure::Case | MatchFailure::SourceCase => {
                self.record_capability("ordered-case", "case")
            }
            MatchFailure::Function(id, _, _) => {
                self.record_capability("function-clauses", &id.to_string())
            }
            MatchFailure::Assignment(_) | MatchFailure::WithElse(_) => {
                self.record_capability("with", "with")
            }
            MatchFailure::TryElse => self.record_capability("try-else", "try else"),
            MatchFailure::TryCatch => self.record_capability("try-catch", "try catch"),
            MatchFailure::Comprehension => self.record_capability("for-list", "for"),
            MatchFailure::BinaryFrame => self.record_capability("for-binary", "binary frame"),
            MatchFailure::Unreachable | MatchFailure::Receive | MatchFailure::Arithmetic(_) => {}
        }
        'clauses: for clause in clauses {
            if let (Some(known), Some(remaining)) = (&known_atoms, &mut remaining)
                && known.is_subset(&covered_atoms)
            {
                remaining.retain(|&ty| !ty.is_atom());
            }
            if let Some(known) = &known_atoms
                && let Some(atoms) = clause_atoms(clause, subject_version)
            {
                if known.is_disjoint(&atoms) {
                    continue;
                }
                covered_atoms.extend(atoms);
            }
            if clause.patterns.len() != roots.len() {
                return Err(self.reject(
                    "EXN-INTERNAL",
                    "incorrect number of clause patterns",
                    &clause.body.span,
                ));
            }
            let mut plan = PatternPlan {
                receive: matches!(failure, MatchFailure::Receive) && self.actor_message.is_some(),
                ..PatternPlan::default()
            };
            let tracing = failure.records_attempts();
            if tracing
                && let Some(head) = &clause.head
                && (head.patterns.len() != clause.patterns.len()
                    || head.guards.len() != clause.guards.len())
            {
                return Err(self.reject(
                    "EXN-INTERNAL",
                    "source clause head differs from its patterns or guards",
                    &clause.body.span,
                ));
            }
            let scalar_patterns = tracing
                && clause.patterns.iter().all(|pattern| {
                    matches!(
                        pattern.node,
                        PatternNode::Wildcard
                            | PatternNode::Variable { .. }
                            | PatternNode::Literal { .. }
                    )
                });
            let mut pattern_ends = Vec::new();
            let mut root_versions = Vec::new();
            if remaining.is_some() {
                case_root_versions(&clause.patterns[0], &mut root_versions);
                if let ExprKind::Variable(version) = subjects[0].kind {
                    root_versions.push(version);
                }
            }
            for ((pattern, subject), value) in clause.patterns.iter().zip(&roots).zip(&subjects) {
                let narrowed = if let Some(remaining) = &remaining {
                    let Some(narrowed) =
                        self.narrow_subject(subject, &mut plan, &pattern.span, |ty, shapes| {
                            remaining
                                .iter()
                                .any(|member| member.canonical_key() == ty.canonical_key())
                                && subject_layout(pattern, ty, shapes)
                                && (clause.guards.is_empty()
                                    || clause.guards.iter().any(|guard| {
                                        case_guard_result(guard, &root_versions, ty, shapes)
                                            .may_succeed()
                                    }))
                        })
                    else {
                        continue 'clauses;
                    };
                    if narrowed.ty.canonical_key() != subject.ty.canonical_key()
                        && let ExprKind::Variable(version) = value.kind
                    {
                        plan.bindings
                            .insert(version, (narrowed.clone(), pattern.span.clone()));
                    }
                    narrowed
                } else {
                    subject.clone()
                };
                // The source case still evaluates its whole subject. Only prune a
                // branch if every returning path constructs a conflicting literal.
                // Inferred atom sets can grow on subsequent analysis passes.
                if matches!(failure, MatchFailure::SourceCase)
                    && let PatternNode::Tuple { items } = &pattern.node
                    && items.iter().enumerate().any(|(index, item)| {
                        pattern_atom(item).is_some_and(|expected| {
                            value
                                .tuple_atom_at(index)
                                .is_some_and(|actual| actual != expected)
                        })
                    })
                {
                    continue 'clauses;
                }
                let matched = if let Some(expected) = pattern_atom(pattern)
                    && let Some(actual) = self.literal_module(value)
                {
                    expected == actual
                } else {
                    self.pattern(
                        pattern,
                        &narrowed,
                        &mut plan,
                        PatternScope { caller, outer },
                    )?
                };
                if !matched {
                    failure.record_attempt(
                        clause,
                        ClauseChecks::Rejected {
                            pattern: scalar_patterns.then_some(pattern_ends.len()),
                        },
                    );
                    continue 'clauses;
                }
                if tracing {
                    pattern_ends.push(plan.checks.len());
                }
            }
            if let Some(index) = self.mismatched_pair_subject(&pair_subjects, &plan.checks) {
                failure.record_attempt(
                    clause,
                    ClauseChecks::Rejected {
                        pattern: Some(index),
                    },
                );
                continue;
            }
            self.refine_list_atoms(&subjects, &mut plan);
            if !self.refine_guard(&clause.guards, &mut plan) {
                failure.record_attempt(clause, ClauseChecks::Rejected { pattern: None });
                continue;
            }
            // Whole-value bindings inherit a receiver or selector from the
            // subject. Restrict these aliases to the matching clause.
            let originals = self.stack.last_mut().and_then(|frame| {
                if pair_subjects.is_empty()
                    && frame.receivers.is_empty()
                    && frame.read_parameters.is_empty()
                {
                    return None;
                }
                let previous = (frame.receivers.clone(), frame.read_parameters.clone());
                for (version, (subject, _)) in &plan.bindings {
                    frame.receivers.remove(version);
                    frame.read_parameters.remove(*version);
                    if subject.steps.is_empty()
                        && let Some(TypedExpr {
                            kind: ExprKind::Variable(source),
                            ..
                        }) = subjects.get(subject.index)
                    {
                        if let Some(module) = previous.0.get(source) {
                            frame.receivers.insert(*version, module.clone());
                        }
                        frame.read_parameters.bind(*version, &previous.1, *source);
                    } else if let Some(sources) = pair_subjects.get(&subject.index) {
                        frame.read_parameters.project_pairs(
                            *version,
                            subject.index,
                            &subject.steps,
                            &plan.checks,
                            sources,
                        );
                    }
                }
                Some(previous)
            });
            let scope = plan.scope(outer);
            let mut guards = self.collection_items(&clause.guards, caller, &scope)?;
            // A guard alternative that the subject types make true always
            // passes, so the clause matches whenever its patterns do, and
            // later clauses can only run when the patterns fail.
            if guards.iter().any(|guard| self.statically_true(guard)) {
                guards.clear();
            }
            if let MatchFailure::Function(id, _, _) = &failure {
                // The call frame has already resolved patterned receiver
                // aliases. A wider speculative hint would erase these facts
                // when joined with the actual base-clause result.
                let mut hints = std::borrow::Cow::Borrowed(scope.as_slice());
                if let Some(frame) = self.stack.last()
                    && !frame.receivers.is_empty()
                {
                    for (version, ty) in hints.to_mut() {
                        if ty.is_atom()
                            && let Some(name) = frame.receivers.get(version)
                        {
                            *ty = self.shapes.atom(name);
                        }
                    }
                }
                if let Some(hint) = self.return_hint(&clause.body, &caller.module, &hints) {
                    self.seed_return(id, hint);
                }
            }
            let granted = export.as_ref().filter(|proof| {
                matches!(clause.patterns.as_slice(), [p] if pattern_atom(p) == Some("true"))
                    && self
                        .stack
                        .last_mut()
                        .is_some_and(|frame| frame.exports.insert((*proof).clone()))
            });
            if matches!(failure, MatchFailure::TryCatch) {
                self.caught_bindings
                    .bind_class(&clause.patterns[0], &subjects[0]);
            }
            let body = self.expression(&clause.body, caller, &scope);
            if let Some(proof) = granted {
                self.stack
                    .last_mut()
                    .expect("active function")
                    .exports
                    .remove(proof);
            }
            let body = body?;
            if let (Some(frame), Some((receivers, parameters))) = (self.stack.last_mut(), originals)
            {
                frame.receivers = receivers;
                frame.read_parameters = parameters;
            }
            if let MatchFailure::Function(id, _, _) = &failure
                && !body.diverges()
            {
                self.seed_return(id, body.ty);
            }
            exhaustive = plan.checks.is_empty() && guards.is_empty();
            if let Some(remaining) = &mut remaining {
                let shapes = &self.shapes;
                remaining.retain(|&ty| {
                    let covers = case_pattern_covers(&clause.patterns[0], ty, shapes)
                        && (clause.guards.is_empty()
                            || clause.guards.iter().any(|guard| {
                                case_guard_result(guard, &root_versions, ty, shapes)
                                    == GuardFact::Boolean(true)
                            }));
                    !covers
                });
                exhaustive |= remaining.is_empty();
            }
            if tracing {
                let pattern_checks = if scalar_patterns {
                    ClausePatternChecks::Scalar
                } else if pattern_ends.last().copied() == Some(plan.checks.len())
                    && plan.bindings.values().all(|(value, _)| {
                        value
                            .steps
                            .iter()
                            .all(|step| matches!(step, MatchStep::Field(_)))
                    })
                    && {
                        let mut bindings = BTreeSet::new();
                        clause
                            .patterns
                            .iter()
                            .all(|pattern| independent_tuple_pattern(pattern, &mut bindings))
                    }
                {
                    ClausePatternChecks::Independent
                } else if plan.singleton_list_repeat(&clause.patterns, &roots, &pattern_ends) {
                    ClausePatternChecks::SingletonListRepeat
                } else {
                    ClausePatternChecks::Prefix
                };
                failure.record_attempt(
                    clause,
                    ClauseChecks::Lowered {
                        index: lowered.len(),
                        pattern_ends,
                        pattern_checks,
                    },
                );
            }
            if let Some(types) = &mut uncovered
                && let PatternNode::Variable {
                    version: Some(version),
                } = clause.patterns[0].node
            {
                types.retain(|&ty| {
                    !clause.guards.iter().any(|guard| {
                        case_guard_result(guard, &[version], ty, &self.shapes)
                            == GuardFact::Boolean(true)
                    })
                });
            }
            lowered.push(plan.clause(guards, body));
            if exhaustive {
                break;
            }
        }
        exhaustive |= uncovered.is_some_and(|types| types.is_empty());
        Ok(self.case_expression(subjects, lowered, exhaustive, failure))
    }

    pub(in crate::analysis) fn case_expression(
        &mut self,
        subjects: Vec<TypedExpr>,
        lowered: Vec<CaseClause>,
        exhaustive: bool,
        failure: MatchFailure,
    ) -> (Type, ExprKind) {
        self.case_with_receiver(subjects, lowered, exhaustive, failure, None)
    }

    // Retain a resolved module operand for the configuration analysis and
    // evaluate all operands exactly once before entering the body.
    pub(in crate::analysis) fn single_module_dispatch(
        &mut self,
        subjects: Vec<TypedExpr>,
        body: TypedExpr,
    ) -> (Type, ExprKind) {
        self.module_dispatch(
            subjects,
            vec![CaseClause {
                checks: Vec::new(),
                bindings: Vec::new(),
                guards: Vec::new(),
                body,
            }],
        )
    }

    pub(in crate::analysis) fn module_dispatch(
        &mut self,
        subjects: Vec<TypedExpr>,
        clauses: Vec<CaseClause>,
    ) -> (Type, ExprKind) {
        self.case_with_receiver(subjects, clauses, true, MatchFailure::Unreachable, Some(0))
    }

    pub(in crate::analysis) fn case_with_receiver(
        &mut self,
        subjects: Vec<TypedExpr>,
        lowered: Vec<CaseClause>,
        exhaustive: bool,
        failure: MatchFailure,
        module_subject: Option<usize>,
    ) -> (Type, ExprKind) {
        let returns: Vec<_> = lowered
            .iter()
            .filter(|clause| !clause.body.diverges())
            .map(|clause| (clause.body.ty, clause.body.first_tuple_atom()))
            .collect();
        let ty = if returns.is_empty() {
            Type::ATOM
        } else {
            self.shapes.union_with_tags(returns)
        };
        (
            ty,
            ExprKind::Case {
                module_subject,
                subjects,
                clauses: lowered,
                exhaustive,
                failure,
            },
        )
    }
}
