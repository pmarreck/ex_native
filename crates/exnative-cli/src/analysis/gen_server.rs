use crate::analysis::Capability;
mod address;
mod callback;
mod change;
pub(super) use directory::Selector;
mod alternatives;
mod directory;
mod multi;
pub use directory::Directory;
#[cfg(feature = "independent")]
pub(crate) use directory::directory_operation;
mod actions;
mod api;
pub use api::{Api, Operation};
mod failure;
mod packet;
mod replace;
mod reply;
mod service;
mod stop;

pub use actions::{ServerActions, ServerEvent};
pub use reply::{ReplyTag, ServerReply};
pub use stop::ServerStop;

pub use service::{
    FailureContext, Request, RequestKind, ServerAnalysis, ServerCallback, ServerRequest,
};

use super::{Analyzer, ExprKind, FunctionId, Type, TypedExpr};
use crate::analysis::CanonicalTypes;
use crate::diagnostic::{Diagnostic, Span};
use crate::shapes::Shape;

pub struct GenServerStartPlan {
    pub argument: TypedExpr,
    pub options: api::StartOptions,
    pub otp: bool,
    pub init: TypedExpr,
    pub state: Option<Type>,
    pub callbacks: Vec<ServerCallback>,
    pub stops: Vec<ServerStop>,
    /// System request and its tagged response, when a state query is reached.
    pub state_query: Option<(Type, Type)>,
    pub suspension: Option<Type>,
    pub terminate: Option<TypedExpr>,
    pub report_policy: Option<TypedExpr>,
    pub actions: Option<ServerActions>,
    pub exit_message: Option<Type>,
    pub down_message: Option<Type>,
    pub exits: CanonicalTypes,
    pub initialization: ServerOutcome,
    pub already_started: Type,
    pub success: Type,
    pub failure: Type,
}

impl GenServerStartPlan {
    /// What the process of the server evaluates, and can end with. The
    /// protected report policy runs after termination. Its failures never
    /// become monitor or startup reasons.
    pub fn process_bodies(&self) -> impl Iterator<Item = &TypedExpr> {
        let callbacks = self.callbacks.iter().map(|callback| &callback.invocation);
        let events = self.actions.iter().flat_map(|actions| {
            let events = actions.received.iter().chain(&actions.continued);
            events.map(|event| &event.invocation)
        });
        std::iter::once(&self.init)
            .chain(callbacks)
            .chain(events)
            .chain(&self.terminate)
    }
}

impl Analyzer<'_> {
    pub(super) fn gen_server_start(
        &mut self,
        module: TypedExpr,
        argument: TypedExpr,
        options: api::StartOptions,
        api: Api,
        relation: api::Relation,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let Some(module_name) = self.literal_module(&module) else {
            return Err(self.reject(
                "EXN-GENSERVER",
                "GenServer needs a literal callback module",
                &module.span,
            ));
        };
        let target = FunctionId::new(&self.project.module_id(&module_name), "init", 1);
        let available = self.definitions.get(&target).is_some_and(|init| {
            init.public
                && init
                    .module_atom
                    .as_ref()
                    .is_none_or(|declared| declared == &module_name)
        });
        self.require_sendable(&argument)?;
        let input = TypedExpr {
            id: format!("{}.init.argument", argument.id),
            span: argument.span.clone(),
            ty: argument.ty,
            kind: ExprKind::ActorCallback,
        };
        let (init_id, inputs) = if available {
            (target, vec![input])
        } else {
            // The failed invocation still takes place in the new process,
            // after registration and only if startup reached the callback.
            let missing = FunctionId::new("ExNative.Native.ServerRegistration", "missing_init", 2);
            if !self
                .definitions
                .get(&missing)
                .is_some_and(|f| f.native_helper)
            {
                return Err(self.reject(
                    "EXN-GENSERVER",
                    format!("GenServer callback {module_name}.init/1 must be public"),
                    &module.span,
                ));
            }
            let receiver = TypedExpr {
                id: format!("{}.callback", module.id),
                span: module.span,
                ty: self.shapes.atom(&module_name),
                kind: ExprKind::Atom(module_name),
            };
            (missing, vec![receiver, input])
        };
        let (target, init_type) = self.visit(&init_id, &inputs, span)?;
        let init = TypedExpr {
            id: format!("{}.init", argument.id),
            span: span.clone(),
            ty: init_type,
            kind: ExprKind::Call(target, inputs),
        };
        self.require_sendable(&init)?;
        let initialization = self.server_outcome(&init)?;
        let init_type = initialization.result;
        let initial_state = self.server_state(init_type);
        let state = initial_state.map(|initial| {
            self.shapes.observe_server_seed(&init_id, initial);
            let previous = self
                .servers
                .previous_states
                .get(&init_id)
                .copied()
                .unwrap_or(initial);
            let state = self.shapes.union([initial, previous]);
            self.seed_server_state(&init_id, state);
            self.shapes.server_slot(&init_id).unwrap_or(state)
        });
        let mut exits = CanonicalTypes::default();
        let mut callbacks = Vec::new();
        let mut stops = Vec::new();
        let mut state_query = None;
        let mut suspension = None;
        if let Some(state) = state {
            self.servers.initializers.insert(init_id.clone(), state);
            for request in self.servers.previous.clone() {
                if request.kind == RequestKind::GetState {
                    let message = self.gen_server_request_message(request);
                    let reply = self.shapes.tuple(vec![Type::ATOM, state]);
                    state_query = Some((message, reply));
                } else if matches!(request.kind, RequestKind::Suspend | RequestKind::Resume) {
                    suspension = Some(self.gen_server_request_message(request));
                } else if matches!(request.kind, RequestKind::Stop | RequestKind::Terminate) {
                    exits.extend(
                        self.shapes
                            .alternatives(&request.payload.ty())
                            .iter()
                            .copied(),
                    );
                    stops.push(self.server_stop_callback(request));
                } else {
                    callbacks.extend(self.server_callback(&init_id, state, request, span)?);
                }
            }
        }

        for callback in &callbacks {
            if callback.request.kind == RequestKind::Call {
                let mut replies = Vec::new();
                self.server_reply_layouts(callback, &mut replies);
                if !replies.is_empty() {
                    let address = match &options.name {
                        None => service::Address::Anonymous,
                        Some(name) => self
                            .literal_module(name)
                            .map_or(service::Address::Unknown, service::Address::Local),
                    };
                    self.servers
                        .callback_replies
                        .entry(callback.request)
                        .or_default()
                        .entry(address)
                        .or_default()
                        .extend(replies);
                }
            }
        }
        let actions = state
            .map(|state| self.server_actions(&init_id, state, init_type, span))
            .transpose()?;
        let mut init_exits = CanonicalTypes::default();
        for (ty, _) in self.server_transfers(&init, super::TransferKind::Exit)? {
            init_exits.extend(self.shapes.alternatives(&ty).iter().copied());
        }
        if let ExprKind::Call(target, _) = &init.kind
            && let Some(reasons) = self.servers.prior_startup_failures.get(target)
        {
            init_exits.extend(reasons.iter());
        }
        for &alternative in self.shapes.alternatives(&init_type) {
            if let Some(Shape::Tuple(fields)) = self.shapes.get(alternative)
                && let [Type::Atom(_), reason] = fields.as_slice()
                && (self
                    .shapes
                    .may_have_tuple_tag(init_type, alternative, "stop")
                    || self
                        .shapes
                        .may_have_tuple_tag(init_type, alternative, "error"))
            {
                init_exits.extend(self.shapes.alternatives(reason).iter().copied());
            }
        }
        let results = callbacks.iter().map(|callback| &callback.outcome).chain(
            actions
                .iter()
                .flat_map(|actions| actions.continued.iter().chain(actions.received.iter()))
                .map(|event| &event.outcome),
        );
        for outcome in results {
            exits.insert(outcome.bad_return);
            let (result, tag) = (outcome.result, outcome.tag.as_deref());
            for &member in self.shapes.alternatives(&result) {
                if let Some(Shape::Tuple(fields)) = self.shapes.get(member)
                    && matches!(fields.len(), 3 | 4)
                    && tag.is_none_or(|literal| literal == "stop")
                    && self.shapes.may_have_tuple_tag(result, member, "stop")
                {
                    exits.extend(self.shapes.alternatives(&fields[1]).iter().copied());
                }
            }
        }
        let bad_return = initialization.bad_return;
        init_exits.insert(bad_return);
        exits.extend(init_exits.iter());
        self.observed_exits.extend(exits.iter());

        let terminate = state
            .map(|state| self.server_termination(&init_id, state, span))
            .transpose()?
            .flatten();
        let pid = self.shapes.actor_pid();
        let directory_owner = options.directory.as_ref().and_then(|directory| {
            match self.shapes.get(directory.probe.ty) {
                Some(Shape::Tuple(fields)) => fields.get(1).copied(),
                _ => None,
            }
        });
        let owner = self
            .shapes
            .union([Type::ATOM, pid].into_iter().chain(directory_owner));
        let already_started = self.shapes.tuple(vec![Type::ATOM, owner]);
        // Startup returns an initializer failure. The completed server can
        // fail with other reasons after the startup call has returned.
        let reason = self
            .shapes
            .union([Type::ATOM, already_started].into_iter().chain(init_exits));
        let mut down_message = None;
        let result_pid = if relation == api::Relation::Monitored {
            let reference = self.shapes.actor_reference();
            down_message = Some(self.observe_monitor_message(pid, reference));
            self.shapes.tuple(vec![pid, reference])
        } else {
            pid
        };
        let success = self.shapes.tuple(vec![Type::ATOM, result_pid]);
        let failure = self.shapes.tuple(vec![Type::ATOM, reason]);
        let exit_message =
            (relation == api::Relation::Linked).then(|| self.observe_exit_message(pid));
        let result = self.shapes.union_with_tags(vec![
            (Type::ATOM, None),
            (success, Some("ok")),
            (failure, Some("error")),
        ]);
        // OTP's LOG_ERROR tests :logger.allow(:error, :gen_server) in
        // the dying process. Programs without the Logger helper have no
        // configuration writes and use its default threshold.
        let allow = FunctionId::new("logger", "report_policy", 2);
        let report_policy = if state.is_some()
            && self
                .definitions
                .get(&allow)
                .is_some_and(|f| f.native_helper)
        {
            let inputs = ["error", "gen_server"].map(|name| TypedExpr {
                id: format!("{}.report.{name}", argument.id),
                span: span.clone(),
                ty: self.shapes.atom(name),
                kind: ExprKind::Atom(name.into()),
            });
            let (target, ty) = self.visit(&allow, &inputs, span)?;
            Some(TypedExpr {
                id: format!("{}.report", argument.id),
                span: span.clone(),
                ty,
                kind: ExprKind::Call(target, inputs.into()),
            })
        } else {
            None
        };
        self.record_capability(Capability::GEN_SERVER, "GenServer startup");
        Ok((
            result,
            ExprKind::GenServerStart(Box::new(GenServerStartPlan {
                argument,
                options,
                otp: api == Api::Erlang,
                init,
                state,
                callbacks,
                stops,
                state_query,
                suspension,
                terminate,
                report_policy,
                actions,
                exit_message,
                down_message,
                exits,
                initialization,
                already_started,
                success,
                failure,
            })),
        ))
    }
}

/// OTP treats a thrown value as a callback return. Errors and exits
/// still follow the protected call's failure path.
pub struct ServerOutcome {
    pub result: Type,
    pub thrown: Option<Type>,
    pub tag: Option<String>,
    pub bad_return: Type,
}

impl Analyzer<'_> {
    fn server_outcome(&mut self, invocation: &TypedExpr) -> Result<ServerOutcome, Diagnostic> {
        let ExprKind::Call(target, _) = &invocation.kind else {
            unreachable!()
        };
        // A thrown reply and a noreply with a continuation can have the
        // same arity. Preserve literal tags before joining the values or
        // the reply payload can become part of the server state.
        let values = self.server_transfers(invocation, super::TransferKind::Throw)?;
        let tag = self.server_result_tag(target);
        let thrown = (!values.is_empty()).then(|| {
            self.shapes
                .union_with_tags(values.iter().map(|(ty, tag)| (*ty, tag.as_deref())))
        });
        let result = if values.is_empty() {
            invocation.ty
        } else {
            self.shapes.union_with_tags(
                std::iter::once((invocation.ty, tag.as_deref()))
                    .chain(values.iter().map(|(ty, tag)| (*ty, tag.as_deref()))),
            )
        };
        let bad_return = self
            .shapes
            .tagged_tuple(vec![Type::ATOM, result], "bad_return_value");
        Ok(ServerOutcome {
            result,
            thrown,
            tag: tag.filter(|_| thrown.is_none()),
            bad_return,
        })
    }
}

impl Analyzer<'_> {
    /// Throws reaching the OTP boundary are callback returns. Exits that
    /// escape init/1 are startup errors. In either case a child actor or an
    /// exhaustive catch consumes the transfer before it reaches the caller.
    fn server_transfers(
        &self,
        invocation: &TypedExpr,
        kind: super::TransferKind,
    ) -> Result<Vec<(Type, Option<String>)>, Diagnostic> {
        use super::CatchReason;
        let mut pending = vec![invocation];
        let mut visited = std::collections::BTreeSet::new();
        let mut values = Vec::new();
        while let Some(expr) = pending.pop() {
            match &expr.kind {
                ExprKind::Call(target, _) | ExprKind::TailCall { target, .. } => {
                    if visited.insert(target)
                        && let Some(function) = self.lowered.get(target)
                    {
                        pending.push(&function.body);
                    }
                }
                ExprKind::Transfer(found, value, _) if *found == kind => {
                    self.require_sendable(value)?;
                    values.push((value.ty, value.first_tuple_atom().map(str::to_owned)));
                }
                ExprKind::TryHandle { body, caught, .. }
                    if caught.iter().any(|(reason, handler)| {
                        matches!(reason, CatchReason::Transfer(found) if *found == kind)
                            && matches!(
                                handler.kind,
                                ExprKind::Case {
                                    exhaustive: true,
                                    ..
                                }
                            )
                    }) =>
                {
                    pending.extend(
                        expr.children()
                            .filter(|child| !std::ptr::eq(*child, body.as_ref())),
                    );
                    continue;
                }
                ExprKind::ActorSpawn { body, .. } | ExprKind::ActorHibernate { body, .. } => {
                    pending.extend(
                        expr.children()
                            .filter(|child| !std::ptr::eq(*child, body.as_ref())),
                    );
                    continue;
                }
                ExprKind::GenServerStart(plan) => {
                    pending.push(&plan.argument);
                    pending.extend(plan.options.name.iter());
                    pending.extend(plan.options.timeout.iter());
                    continue;
                }
                _ => {}
            }
            pending.extend(expr.children());
        }
        Ok(values)
    }
}
