//! Infer source stack shapes for both caught exceptions and actor
//! monitor notifications. Only reachable raises constrain their layouts.
use super::{
    ActorFailures, Analyzer, ArithmeticFailureLayout, Diagnostic, ExprKind, FailureLayout,
    FunctionClauseFailureLayout, FunctionId, MatchException, MatchFailure, Projection, RaiseKind,
    Target, TransferKind, Type, UnitSource, actor_division_name, catch, cond_failure_span,
    match_exception_terms,
};
use std::collections::{BTreeMap, BTreeSet};

mod sites;
impl Analyzer<'_> {
    pub(super) fn actor_failures(&mut self) -> Option<ActorFailures> {
        // A callback throw is a return, while an ordinary actor can die
        // with nocatch. The same helper may be reached in both contexts.
        let mut pending = Vec::new();
        let mut startups = BTreeMap::new();
        for function in self.lowered.values() {
            function.body.walk(&mut |expr| match &expr.kind {
                ExprKind::SupervisorStart(plan) => {
                    if let Some(init) = &plan.initialize {
                        pending.push((&init.call, false));
                    }
                }
                ExprKind::GenServerStart(plan) => {
                    let ExprKind::Call(target, _) = &plan.init.kind else {
                        unreachable!("init callback")
                    };
                    startups.entry(target.clone()).or_insert(&plan.init);
                    pending.push((&plan.init, false));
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
                    // The protected report policy runs after termination.
                    // Its failures never become monitor or startup reasons.
                    pending.extend(plan.terminate.iter().map(|call| (call, false)));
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

        let startups: Vec<_> = startups
            .into_iter()
            .map(|(id, init)| (id, self.failure_sites(vec![(init, false)])))
            .collect();
        let sites::Sites {
            has_callback_exit,
            raised,
            library,
            thrown,
            erlang,
            exceptions,
            matched,
            bad_boolean,
            builtin_arguments,
            source_arguments,
            function_arguments,
            has_arithmetic,
            has_raised_arithmetic,
            has_badarg,
            has_erlang_atom,
            has_cond_clause,
            has_timeout_value,
            ..
        } = self.failure_sites(pending);
        if raised.is_empty()
            && library.is_empty()
            && !has_callback_exit
            && thrown.is_empty()
            && erlang.is_empty()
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
                    RaiseKind::Runtime | RaiseKind::ExplicitRuntime => "RuntimeError",
                    RaiseKind::Argument => "ArgumentError",
                };
                let payload = self.exception_shape(class);
                let reason = self.shapes.tuple(vec![payload, raised_stack]);
                (kind, FailureLayout { payload, reason })
            })
            .collect();
        let library = library
            .into_iter()
            .map(|exception| {
                let payload = self.exception_shape(exception.class());
                let reason = self.shapes.tuple(vec![payload, raised_stack]);
                (exception, FailureLayout { payload, reason })
            })
            .collect();
        let erlang = erlang
            .into_iter()
            .map(|(repr, payload)| {
                let reason = self.shapes.tuple(vec![payload, stack]);
                (repr, FailureLayout { payload, reason })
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
        let all = ActorFailures {
            reads_stack: self.stacktrace_requested,
            raised_stack,
            stack,
            stack_body,
            frame_argument,
            location_value,
            file,
            error_info,
            raised,
            library,
            thrown,
            erlang,
            exceptions,
            matched,
            bad_boolean,
            arithmetic,
            raised_arithmetic,
            badarg,
            erlang_atom,
            builtin_arguments,
            argument_lists: self.argument_lists.clone(),
            source_arguments,
            cond_clause,
            timeout_value,
            function_clause,
        };
        self.servers.startup_failures = startups
            .into_iter()
            .map(|(id, sites)| (id, sites.reasons(&all, &mut self.shapes)))
            .filter(|(_, reasons)| !reasons.is_empty())
            .collect();
        Some(all)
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

// Use the same module ownership and version data as Application.spec/2.
// Nothing from an unreferenced dependency needs to reach the executable.
pub(super) fn frame_applications(
    project: &crate::wire::Project,
    analyzer: &Analyzer<'_>,
) -> BTreeMap<String, String> {
    use crate::wire::Node;
    let mut labels = BTreeMap::new();
    if !analyzer
        .reachability
        .capabilities
        .contains_key("gen-server")
    {
        return labels;
    }
    let reachable: BTreeSet<_> = analyzer
        .lowered
        .values()
        .map(|function| function.origin.module.as_str())
        .collect();
    for spec in &project.application_specs {
        let Some(Node::List { items, tail: None }) = spec.metadata.get("vsn").map(|v| &v.node)
        else {
            continue;
        };
        let version: Option<String> = items
            .iter()
            .map(|item| match &item.node {
                Node::Integer { decimal } => char::from_u32(decimal.parse().ok()?),
                _ => None,
            })
            .collect();
        let Some(version) = version else { continue };
        for module in &spec.modules {
            if reachable.contains(module.as_str()) {
                labels.insert(module.clone(), format!("({} {version}) ", spec.app));
            }
        }
    }
    labels
}
