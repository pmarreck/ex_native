//! Infer source stack shapes for both caught exceptions and actor
//! monitor notifications. Only reachable raises constrain their layouts.
use super::{
    ActorFailures, Analyzer, ArithmeticFailureLayout, Diagnostic, ExprKind, FailureLayout,
    FunctionClauseFailureLayout, FunctionId, MatchException, MatchFailure, Projection, RaiseKind,
    Target, TransferKind, Type, UnitSource, actor_division_name, cond_failure_span,
    match_exception_terms,
};
use std::collections::{BTreeMap, BTreeSet};

impl Analyzer<'_> {
    pub(super) fn actor_failures(&mut self) -> Option<ActorFailures> {
        // A callback throw is a return, while an ordinary actor can die
        // with nocatch. The same helper may be reached in both contexts.
        let mut pending = Vec::new();
        for function in self.lowered.values() {
            function.body.walk(&mut |expr| match &expr.kind {
                ExprKind::GenServerStart(plan) => {
                    // A failed callback terminates the server. Callers and
                    // ordinary monitors both receive the exception and trace.
                    pending.extend(
                        plan.callbacks
                            .iter()
                            .map(|callback| (&callback.invocation, false)),
                    );
                    if let Some(actions) = &plan.actions {
                        pending.extend(
                            actions
                                .received
                                .iter()
                                .chain(&actions.continued)
                                .map(|event| (&event.invocation, false)),
                        );
                    }
                    pending.extend(plan.terminate.iter().map(|call| (call, true)));
                }
                ExprKind::ActorSpawn { body, .. } | ExprKind::ActorHibernate { body, .. } => {
                    pending.push((body.as_ref(), true))
                }
                ExprKind::TryHandle {
                    body,
                    caught,
                    rescues,
                    ..
                } if self.stacktrace_requested
                    && (caught
                        .iter()
                        .any(|(_, handler)| handler.uses_caught_stack())
                        || rescues
                            .iter()
                            .any(|handler| handler.body.uses_caught_stack())) =>
                {
                    pending.push((body.as_ref(), true));
                }
                _ => {}
            });
        }

        let mut checked = BTreeSet::new();
        let mut raised = BTreeSet::new();
        let mut thrown = BTreeMap::new();
        let mut exceptions = BTreeMap::new();
        let mut matched = BTreeMap::new();
        let mut bad_boolean = BTreeMap::new();
        let mut builtin_arguments = BTreeMap::new();
        let mut source_arguments = BTreeMap::new();
        let mut has_arithmetic = false;
        let mut has_raised_arithmetic = false;
        let mut has_badarg = false;
        let mut has_erlang_atom = false;
        let mut has_cond_clause = false;
        let mut has_timeout_value = false;
        let mut function_arguments = BTreeMap::new();
        // Retain one term per runtime layout. The generated stack and error
        // dispatchers select variants by storage, never by atom facts.
        let retained = |ty| (self.shapes.repr(ty), ty);
        let failure = |(kind, ty)| ((kind, self.shapes.repr(ty)), ty);
        while let Some((body, uncaught_throw)) = pending.pop() {
            body.walk(&mut |expr| match &expr.kind {
                ExprKind::Call(target, _) if checked.insert((target.clone(), uncaught_throw)) => {
                    pending.push((&self.lowered[target].body, uncaught_throw));
                }
                ExprKind::Raise(kind, _, Some(_)) => {
                    raised.insert(*kind);
                }
                ExprKind::BifArgumentError {
                    origin: Some(_), ..
                }
                | ExprKind::ClockTime {
                    unit: Some(UnitSource::Operand(_)),
                    origin: Some(_),
                    ..
                } => {
                    has_badarg = true;
                }
                ExprKind::FileHandle(call)
                    if self.target == Target::Actor && call.operation.can_report_wrong_owner() =>
                {
                    has_erlang_atom = true;
                }
                ExprKind::ErlangAtomRaise { .. } => {
                    has_erlang_atom = true;
                }
                ExprKind::ConvertTimeUnit {
                    operands,
                    from,
                    to,
                    origin: Some(_),
                    ..
                } if !operands[0].ty.is_integer()
                    || matches!(from, UnitSource::Operand(_))
                    || matches!(to, UnitSource::Operand(_)) =>
                {
                    has_badarg = true;
                }
                ExprKind::RaiseKeyError {
                    exception,
                    origin: Some(_),
                }
                | ExprKind::RaiseException {
                    exception,
                    origin: Some(_),
                    ..
                } => {
                    exceptions.extend([retained(exception.ty)]);
                }
                ExprKind::Transfer(TransferKind::Throw, value, Some(_))
                    if uncaught_throw && self.shapes.is_sendable(value.ty) =>
                {
                    thrown.extend(self.shapes.alternatives(&value.ty).iter().copied().map(retained));
                }
                ExprKind::BadBoolean {
                    value,
                    origin: Some(_),
                    ..
                } if self.shapes.is_sendable(value.ty) => {
                    bad_boolean.extend([retained(value.ty)]);
                }
                ExprKind::Case {
                    failure: MatchFailure::Function(_, Some(arguments), _),
                    exhaustive: false,
                    ..
                } => {
                    function_arguments.extend([retained(*arguments)]);
                }
                ExprKind::MapHasKey {
                    bad_map: Some(term),
                    actor_arguments: Some(arguments),
                    ..
                }
                | ExprKind::MapSize {
                    bad_map: Some(term),
                    actor_arguments: Some(arguments),
                    ..
                } => {
                    builtin_arguments.extend([retained(*arguments)]);
                    matched.extend([failure((MatchException::BadMap, *term))]);
                }
                ExprKind::MapGetRequired {
                    actor_arguments,
                    ..
                } => {
                    builtin_arguments.extend(actor_arguments.iter().copied().map(retained));
                    matched.extend(
                        match_exception_terms(&expr.kind)
                            .filter(|(_, ty)| self.shapes.is_sendable(*ty)).map(failure),
                    );
                }
                ExprKind::MapReplace(replacement) => {
                    builtin_arguments.extend(replacement.actor_arguments.map(retained));
                    matched.extend(
                        match_exception_terms(&expr.kind)
                            .filter(|(_, ty)| self.shapes.is_sendable(*ty)).map(failure),
                    );
                }
                ExprKind::ListLength {
                    actor_arguments: Some(arguments),
                    ..
                }
                | ExprKind::TupleSize {
                    actor_arguments: Some(arguments),
                    ..
                }
                | ExprKind::Project {
                    projection: Projection::ActorTupleElement { arguments, .. },
                    ..
                }
                | ExprKind::DynamicTupleElement {
                    actor_arguments: Some(arguments),
                    ..
                }
                | ExprKind::BitSize {
                    actor_arguments: Some(arguments),
                    ..
                }
                | ExprKind::BinaryPart {
                    actor_arguments: Some(arguments),
                    ..
                }
                | ExprKind::AtomToBinary {
                    actor_arguments: Some(arguments),
                    ..
                } => {
                    builtin_arguments.extend([retained(*arguments)]);
                    has_badarg = true;
                }
                ExprKind::BadMap { value, arguments }
                    if self.shapes.is_sendable(value.ty) && self.shapes.is_sendable(arguments.ty) =>
                {
                    source_arguments.extend([retained(arguments.ty)]);
                    matched.extend([failure((MatchException::BadMap, value.ty))]);
                }
                kind => {
                    has_arithmetic |= actor_division_name(kind).is_some();
                    has_raised_arithmetic |= matches!(kind, ExprKind::ErlangRaise { reason, origin: Some(_) }
                        if matches!(&reason.kind, ExprKind::Atom(name) if name == "badarith"))
                        || matches!(kind, ExprKind::Case { exhaustive: false, failure: MatchFailure::Arithmetic(_), .. });
                    has_cond_clause |= cond_failure_span(kind, &self.shapes).is_some();
                    has_timeout_value |= expr.actor_timeout_failure_span().is_some();
                    for (exception, ty) in match_exception_terms(kind) {
                        if (matches!(exception, MatchException::Key | MatchException::MapKey | MatchException::BadFunction | MatchException::BadArity)
                            || matches!(kind, ExprKind::MapField { .. })
                            || matches!(kind, ExprKind::ErlangMatchRaise { .. })
                            || matches!(kind, ExprKind::Case { failure, .. } if failure.actor_exception().is_some()))
                            && self.shapes.is_sendable(ty)
                        {
                            matched.extend([failure((exception, ty))]);
                        }
                    }
                }
            });
        }
        if raised.is_empty()
            && thrown.is_empty()
            && exceptions.is_empty()
            && matched.is_empty()
            && bad_boolean.is_empty()
            && !has_arithmetic
            && !has_raised_arithmetic
            && !has_badarg
            && !has_erlang_atom
            && !has_cond_clause
            && !has_timeout_value
            && function_arguments.is_empty()
            && !self.stacktrace_requested
        {
            return None;
        }

        let operands = has_arithmetic.then(|| self.shapes.list(Some(Type::Integer)));
        let frame_argument = self.shapes.union(
            [Type::Integer]
                .into_iter()
                .chain(operands)
                .chain(builtin_arguments.values().copied())
                .chain(source_arguments.values().copied())
                .chain(function_arguments.values().copied()),
        );
        let (stack_body, location_value, file, error_info) =
            self.source_stack_layout(frame_argument);
        let stack = self
            .caught_stack_layout
            .filter(|&slot| self.shapes.recursive_source_stack_body(slot).is_some())
            .unwrap_or(stack_body);
        let raised_arithmetic =
            has_raised_arithmetic.then(|| self.shapes.tuple(vec![Type::ATOM, stack]));
        let badarg = has_badarg.then(|| self.shapes.tuple(vec![Type::ATOM, stack]));
        let erlang_atom = has_erlang_atom.then(|| self.shapes.tuple(vec![Type::ATOM, stack]));
        let cond_clause = has_cond_clause.then(|| self.shapes.tuple(vec![Type::ATOM, stack]));
        let timeout_value = has_timeout_value.then(|| self.shapes.tuple(vec![Type::ATOM, stack]));
        let arithmetic = operands.map(|operands| ArithmeticFailureLayout {
            operands,
            reason: self.shapes.tuple(vec![Type::ATOM, stack]),
        });
        let function_clause =
            (!function_arguments.is_empty()).then(|| FunctionClauseFailureLayout {
                arguments: function_arguments,
                reason: self.shapes.tuple(vec![Type::ATOM, stack]),
            });
        // Explicit raises have a source arity at every depth. Including
        // function-clause arguments here would let a mailbox value flow
        // into an unrelated RuntimeError frame.
        let raised_stack = self.source_stack_layout(Type::Integer).0;
        let raised = raised
            .into_iter()
            .map(|kind| {
                let class = match kind {
                    RaiseKind::Runtime => "RuntimeError",
                    RaiseKind::Argument => "ArgumentError",
                };
                let payload = self.exception_shape(class);
                let reason = self.shapes.tuple(vec![payload, raised_stack]);
                (kind, FailureLayout { payload, reason })
            })
            .collect();
        let thrown = thrown
            .into_iter()
            .map(|(repr, ty)| {
                let payload = self.shapes.tagged_tuple(vec![Type::ATOM, ty], "nocatch");
                let reason = self.shapes.tuple(vec![payload, stack]);
                (repr, FailureLayout { payload, reason })
            })
            .collect();
        // A raised exception struct exits its process with
        // `{exception, stacktrace}`.
        let exceptions = exceptions
            .into_iter()
            .map(|(repr, ty)| {
                let reason = self.shapes.tuple(vec![ty, raised_stack]);
                (
                    repr,
                    FailureLayout {
                        payload: ty,
                        reason,
                    },
                )
            })
            .collect();
        let matched = matched
            .into_iter()
            .map(|((exception, repr), ty)| {
                let payload = self.match_error_payload(exception, ty);
                let reason = self.shapes.tuple(vec![payload, stack]);
                ((exception, repr), (ty, FailureLayout { payload, reason }))
            })
            .collect();
        let bad_boolean = bad_boolean
            .into_iter()
            .map(|(repr, ty)| {
                let payload = self.shapes.tuple(vec![Type::ATOM, Type::ATOM, ty]);
                let reason = self.shapes.tuple(vec![payload, stack]);
                (repr, (ty, FailureLayout { payload, reason }))
            })
            .collect();
        Some(ActorFailures {
            raised_stack,
            stack,
            stack_body,
            frame_argument,
            location_value,
            file,
            error_info,
            raised,
            thrown,
            exceptions,
            matched,
            bad_boolean,
            arithmetic,
            raised_arithmetic,
            badarg,
            erlang_atom,
            builtin_arguments,
            source_arguments,
            cond_clause,
            timeout_value,
            function_clause,
        })
    }

    pub(super) fn source_stack_layout(&mut self, frame_argument: Type) -> (Type, Type, Type, Type) {
        let file = self.shapes.list(Some(Type::Integer));
        let error_info = self.shapes.map_literal(
            Some((Type::ATOM, Type::ATOM)),
            Some(BTreeMap::from([("module".into(), Type::ATOM)])),
            false,
        );
        let location_value = self.shapes.union([file, Type::Integer, error_info]);
        let property = self.shapes.tuple(vec![Type::ATOM, location_value]);
        let location = self.shapes.list(Some(property));
        let frame = self
            .shapes
            .tuple(vec![Type::ATOM, Type::ATOM, frame_argument, location]);
        let stack = self.shapes.list(Some(frame));
        (stack, location_value, file, error_info)
    }

    pub(super) fn with_caught_stack<T>(
        &mut self,
        lower: impl FnOnce(&mut Self) -> Result<T, Diagnostic>,
    ) -> Result<T, Diagnostic> {
        let saved = self.caught_stack_depth.replace(self.stack.len());
        let bindings = std::mem::take(&mut self.caught_bindings);
        let lowered = lower(self);
        self.caught_stack_depth = saved;
        self.caught_bindings = bindings;
        lowered
    }

    pub(super) fn source_origin(&self) -> Option<FunctionId> {
        (self.target == Target::Actor || self.caught_stack_layout.is_some())
            .then(|| self.stack_origin())
    }

    pub(super) fn stack_origin(&self) -> FunctionId {
        let source = &self
            .stack
            .last()
            .expect("lowering a source function")
            .source;
        let definition = self.definitions[source];
        let module = definition.module_atom.as_deref().unwrap_or(&source.module);
        let (name, arity) = definition
            .stack_origin
            .as_ref()
            .map_or((source.name.as_str(), source.arity), |origin| {
                (origin.name.as_str(), origin.arity)
            });
        FunctionId::new(module, name, arity)
    }
}
