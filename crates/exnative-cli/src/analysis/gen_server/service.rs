use super::{Analyzer, Diagnostic, ExprKind, FunctionId, Shape, Span, Type, TypedExpr};
use crate::analysis::CanonicalTypes;
use crate::analysis::TransferKind;
use crate::compare::Comparison;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum RequestKind {
    Call,
    Cast,
    Stop,
    GetState,
    ReplaceState,
    Terminate,
    Suspend,
    Resume,
}

impl RequestKind {
    pub fn tag(self) -> &'static str {
        match self {
            Self::Call => "$gen_call",
            Self::Cast => "$gen_cast",
            Self::Stop => "$gen_stop",
            Self::GetState
            | Self::Terminate
            | Self::ReplaceState
            | Self::Suspend
            | Self::Resume => "system",
        }
    }

    pub fn system_command(self) -> Option<&'static str> {
        match self {
            Self::GetState => Some("get_state"),
            Self::ReplaceState => Some("replace_state"),
            Self::Terminate => Some("terminate"),
            Self::Suspend => Some("suspend"),
            Self::Resume => Some("resume"),
            Self::Call | Self::Cast | Self::Stop => None,
        }
    }

    pub fn includes_payload(self) -> bool {
        self.system_command().is_none() || self == Self::Terminate
    }

    fn callback(self) -> (&'static str, usize) {
        match self {
            Self::Call => ("handle_call", 3),
            Self::Cast => ("handle_cast", 2),
            Self::GetState
            | Self::Terminate
            | Self::ReplaceState
            | Self::Suspend
            | Self::Resume => {
                unreachable!("system queries bypass callbacks")
            }
            Self::Stop => unreachable!("stop has its own termination callback"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Request {
    pub kind: RequestKind,
    pub payload: crate::shapes::TypeKey,
}

#[derive(Default)]
pub struct ServerAnalysis {
    pub prior_failures: CanonicalTypes,
    pub recursive_calls: BTreeSet<String>,
    pub recursive_reasons: CanonicalTypes,
    pub(in crate::analysis) call_frames: BTreeMap<String, CanonicalTypes>,
    pub previous: BTreeSet<Request>,
    pub observed: BTreeSet<Request>,
    pub initializers: BTreeMap<FunctionId, Type>,
    pub previous_states: BTreeMap<FunctionId, Type>,
    pub observed_states: BTreeMap<FunctionId, Type>,
    pub prior_replies: CanonicalTypes,
    pub observed_replies: CanonicalTypes,
    pub prior_continuations: BTreeMap<FunctionId, Type>,
    pub observed_continuations: BTreeMap<FunctionId, Type>,
}

pub struct ServerCallback {
    pub request: Request,
    pub message: Type,
    pub invocation: TypedExpr,
    pub outcome: super::ServerOutcome,
}

pub struct ServerRequest {
    pub kind: RequestKind,
    pub destination: TypedExpr,
    pub payload: TypedExpr,
    pub message: Type,
    pub call: Option<CallPlan>,
}

/// The usual exit wraps the reason in a public call frame. OTP stop
/// instead exits with the reason itself except on a self-call, which
/// identifies sys:terminate/3 with the resolved PID.
#[derive(Clone, Copy)]
pub enum FailureContext {
    Wrapped {
        module: &'static str,
        operation: &'static str,
        timeout: bool,
    },
    ErlangStop {
        pid: Type,
        reason: Type,
        self_call: Type,
    },
}

pub struct CallPlan {
    pub context: FailureContext,
    pub timeout: TypedExpr,
    pub down: Type,
    pub replies: Vec<Type>,
    pub failure: TypedExpr,
    pub matches_stop: Option<TypedExpr>,
}

impl Analyzer<'_> {
    pub(super) fn seed_server_state(&mut self, init: &FunctionId, state: Type) {
        let previous = self
            .servers
            .observed_states
            .get(init)
            .copied()
            .unwrap_or(state);
        self.servers
            .observed_states
            .insert(init.clone(), self.shapes.union([previous, state]));
    }

    pub(super) fn server_result_tag(&self, target: &FunctionId) -> Option<String> {
        self.lowered
            .get(target)
            .and_then(|body| body.body.first_tuple_atom())
            .map(str::to_owned)
    }

    pub(super) fn observe_server_states(
        &mut self,
        init: &FunctionId,
        state: Type,
        result: Type,
        literal_tag: Option<&str>,
    ) {
        let mut layouts = vec![state];
        for &member in self.shapes.alternatives(&result) {
            let Some(Shape::Tuple(fields)) = self.shapes.get(member) else {
                continue;
            };
            let have_tag = |tag| {
                literal_tag.is_none_or(|literal| literal == tag)
                    && self.shapes.may_have_tuple_tag(result, member, tag)
            };
            if matches!(fields.len(), 3 | 4) && have_tag("reply") {
                layouts.push(fields[2]);
            }
            if matches!(fields.len(), 2 | 3) && have_tag("noreply") {
                layouts.push(fields[1]);
            }
            if matches!(fields.len(), 3 | 4) && have_tag("stop") {
                layouts.extend(fields.last().copied());
            }
        }
        let refined = self.shapes.union(layouts);
        self.seed_server_state(init, refined);
    }

    pub(super) fn server_callback(
        &mut self,
        init: &FunctionId,
        state: Type,
        request: Request,
        span: &Span,
    ) -> Result<Option<ServerCallback>, Diagnostic> {
        if request.kind == RequestKind::ReplaceState {
            let callback = self.state_replacement(request, state, span)?;
            self.observe_server_states(init, state, callback.outcome.result, Some("reply"));
            return Ok(Some(callback));
        }
        let (name, arity) = request.kind.callback();
        let callback = FunctionId::new(&init.module, name, arity);
        if !self
            .definitions
            .get(&callback)
            .is_some_and(|definition| definition.public)
        {
            return Ok(None);
        }
        let input = |index, ty| TypedExpr {
            id: format!("{init}.{name}.{index}"),
            span: span.clone(),
            ty,
            kind: ExprKind::GenServerInput(index),
        };
        let mut arguments = vec![input(0, request.payload.ty())];
        if request.kind == RequestKind::Call {
            let from = self.gen_server_from();
            arguments.push(input(1, from));
        }
        arguments.push(input(arity - 1, state));
        let (target, result) = self.visit(&callback, &arguments, span)?;
        let invocation = TypedExpr {
            id: format!("{init}.{name}.result"),
            span: span.clone(),
            ty: result,
            kind: ExprKind::Call(target, arguments),
        };
        let message = self.gen_server_request_message(request);
        let outcome = self.server_outcome(&invocation)?;
        self.observe_server_states(init, state, outcome.result, outcome.tag.as_deref());
        self.observe_continuations(init, outcome.result, outcome.tag.as_deref(), false);
        Ok(Some(ServerCallback {
            request,
            message,
            invocation,
            outcome,
        }))
    }

    pub(super) fn server_state(&mut self, initialized: Type) -> Option<Type> {
        let states: Vec<_> = self
            .shapes
            .alternatives(&initialized)
            .iter()
            .filter_map(|&layout| {
                let Some(Shape::Tuple(fields)) = self.shapes.get(layout) else {
                    return None;
                };
                (fields.len() >= 2 && self.shapes.may_have_tuple_tag(initialized, layout, "ok"))
                    .then_some(fields[1])
            })
            .collect();
        (!states.is_empty()).then(|| self.shapes.union(states))
    }

    pub(super) fn gen_server_from(&mut self) -> Type {
        let pid = self.shapes.actor_pid();
        let reference = self.shapes.actor_reference();
        self.shapes.tuple(vec![pid, reference])
    }

    pub(super) fn gen_server_request_message(&mut self, request: Request) -> Type {
        let mut fields = vec![Type::ATOM];
        if request.kind != RequestKind::Cast {
            fields.push(self.gen_server_from());
        }
        fields.push(
            if matches!(
                request.kind,
                RequestKind::ReplaceState | RequestKind::Terminate
            ) {
                self.shapes.tuple(vec![Type::ATOM, request.payload.ty()])
            } else {
                request.payload.ty()
            },
        );
        self.shapes.tuple(fields)
    }

    fn server_reply_layouts(&self, callback: &ServerCallback, replies: &mut Vec<Type>) {
        let result = callback.outcome.result;
        for &member in self.shapes.alternatives(&result) {
            let Some(Shape::Tuple(fields)) = self.shapes.get(member) else {
                continue;
            };
            let tags = |tag| {
                callback
                    .outcome
                    .tag
                    .as_deref()
                    .is_none_or(|known| known == tag)
                    && self.shapes.may_have_tuple_tag(result, member, tag)
            };
            if (matches!(fields.len(), 3 | 4) && tags("reply"))
                || (fields.len() == 4 && tags("stop"))
            {
                if tags("reply") {
                    replies.push(fields[1]);
                }
                if fields.len() == 4 && tags("stop") {
                    replies.push(fields[2]);
                }
            }
        }
    }

    pub(in crate::analysis) fn server_request(
        &mut self,
        api: super::Api,
        kind: RequestKind,
        destination: TypedExpr,
        mut payload: TypedExpr,
        timeout: Option<TypedExpr>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        self.record_capability("gen-server", kind.tag());
        let pid = self.shapes.actor_pid();
        if self
            .shapes
            .alternatives(&destination.ty)
            .iter()
            .any(|candidate| !candidate.is_atom() && !self.shapes.same_repr(*candidate, pid))
        {
            return Err(self.reject(
                "EXN-GENSERVER",
                "expected a local PID or registered name",
                &destination.span,
            ));
        }
        self.require_sendable(&payload)?;
        if let ExprKind::Tuple(_) = &payload.kind
            && let Some(tag) = payload.first_tuple_atom().map(str::to_owned)
            && let Some(Shape::Tuple(fields)) = self.shapes.get(payload.ty)
        {
            payload.ty = self.shapes.tagged_tuple(fields.clone(), &tag);
        }
        let request = Request {
            kind,
            payload: payload.ty.canonical_key(),
        };
        self.servers.observed.insert(request);
        let message = self.gen_server_request_message(request);
        self.observed_messages
            .insert((message, Some(kind.tag().into())));
        if kind == RequestKind::Cast {
            return Ok((
                Type::ATOM,
                ExprKind::GenServerRequest(Box::new(ServerRequest {
                    kind,
                    destination,
                    payload,
                    message,
                    call: None,
                })),
            ));
        }

        let mut reasons = CanonicalTypes::from_iter([Type::ATOM]);
        let mut replies = Vec::new();
        if kind == RequestKind::GetState {
            // Queries can appear before a start in traversal order. The next
            // pass knows each server's state after casts and continuations.
            reasons.extend(self.servers.prior_failures.iter());
            replies.extend(self.servers.previous_states.values().copied());
            replies.extend(self.servers.initializers.values().copied());
            if replies.is_empty() {
                replies.push(Type::ATOM);
            }
        } else if kind == RequestKind::ReplaceState {
            reasons.extend(self.servers.prior_failures.iter());
            let mut states = self.servers.previous_states.clone();
            states.extend(self.servers.initializers.clone());
            for state in states.into_values() {
                let callback = self.state_replacement(request, state, span)?;
                self.server_reply_layouts(&callback, &mut replies);
            }
        } else if kind.system_command().is_some() {
            reasons.extend(self.servers.prior_failures.iter());
            replies.push(Type::ATOM);
        } else if kind == RequestKind::Call {
            // A cast, continuation or another request can crash the
            // destination before it processes this call.
            reasons.extend(self.servers.prior_failures.iter());
            for (init, state) in self.servers.initializers.clone() {
                if let Some(callback) = self.server_callback(&init, state, request, span)? {
                    self.server_reply_layouts(&callback, &mut replies);
                    self.server_call_reasons(&callback, &mut reasons);
                }
            }
            if replies.is_empty() {
                replies.extend(self.servers.prior_replies.iter());
                if replies.is_empty() {
                    replies.push(Type::ATOM);
                }
            }
        }
        replies.sort_unstable_by_key(|ty| ty.canonical_key());
        replies.dedup_by_key(|ty| ty.canonical_key());
        let result = if replies.is_empty() {
            Type::ATOM
        } else {
            self.shapes.union(replies.iter().copied())
        };
        let reference = self.shapes.actor_reference();
        let messages = replies
            .into_iter()
            .map(|reply| {
                let wire = if kind == RequestKind::GetState {
                    self.shapes.tuple(vec![Type::ATOM, reply])
                } else {
                    reply
                };
                self.shapes.tuple(vec![reference, wire])
            })
            .collect::<Vec<_>>();
        self.observed_messages
            .extend(messages.iter().map(|&message| (message, None)));
        let down = self.observe_monitor_message(pid, reference);
        let explicit_timeout = timeout.is_some();
        let timeout = timeout.unwrap_or_else(|| TypedExpr {
            id: format!("{}.timeout", destination.id),
            span: span.clone(),
            ty: Type::Integer,
            kind: ExprKind::Integer(5_000),
        });
        if kind.system_command().is_none() {
            self.server_timeout(&timeout)?;
        }
        let reason = self.server_call_reason(kind, &destination, reasons);
        let (ty, context) = match (api, kind) {
            (super::Api::Erlang, RequestKind::Stop) => {
                let self_call = self.server_exit_frame(
                    Type::ATOM,
                    Type::ATOM,
                    pid,
                    Some(payload.ty),
                    Some(timeout.ty),
                );
                (
                    self.shapes.union([reason, self_call]),
                    FailureContext::ErlangStop {
                        pid,
                        reason,
                        self_call,
                    },
                )
            }
            (_, RequestKind::Cast) => unreachable!("casts have no failure continuation"),
            _ => {
                let (module, operation, include_timeout) = match api {
                    super::Api::Elixir => (
                        "Elixir.GenServer",
                        if kind == RequestKind::Stop {
                            "stop"
                        } else {
                            "call"
                        },
                        true,
                    ),
                    super::Api::Erlang => match kind.system_command() {
                        Some(command) => ("sys", command, explicit_timeout),
                        None => ("gen_server", "call", explicit_timeout),
                    },
                };
                let operation_type = if kind == RequestKind::ReplaceState {
                    self.shapes.tuple(vec![Type::ATOM, payload.ty])
                } else {
                    Type::ATOM
                };
                let frame = self.server_exit_frame(
                    operation_type,
                    reason,
                    destination.ty,
                    kind.includes_payload().then_some(payload.ty),
                    include_timeout.then_some(timeout.ty),
                );
                (
                    frame,
                    FailureContext::Wrapped {
                        module,
                        operation,
                        timeout: include_timeout,
                    },
                )
            }
        };
        if kind == RequestKind::Call {
            self.servers
                .call_frames
                .entry(destination.id.clone())
                .or_default()
                .insert(ty);
        }
        let failure = TypedExpr {
            id: format!("{}.failure", destination.id),
            span: span.clone(),
            ty: Type::ATOM,
            kind: ExprKind::Transfer(
                TransferKind::Exit,
                Box::new(TypedExpr {
                    id: format!("{}.failure.reason", destination.id),
                    span: span.clone(),
                    ty,
                    kind: ExprKind::GenServerFailure,
                }),
                self.source_origin().map(crate::analysis::RaiseOrigin::Call),
            ),
        };
        let matches_stop = (kind == RequestKind::Stop).then(|| {
            let last = self.provisional_actor_exit();
            let local = |role: &str, actual, ty| {
                Box::new(TypedExpr {
                    id: format!("{}.stop.{role}", destination.id),
                    span: span.clone(),
                    ty,
                    kind: ExprKind::GenServerStopValue { actual },
                })
            };
            TypedExpr {
                id: format!("{}.stop.matches", destination.id),
                span: span.clone(),
                ty: Type::ATOM,
                kind: ExprKind::Compare(
                    Comparison::ExactEqual,
                    local("actual", true, last),
                    local("expected", false, payload.ty),
                ),
            }
        });
        Ok((
            result,
            ExprKind::GenServerRequest(Box::new(ServerRequest {
                kind,
                destination,
                payload,
                message,
                call: Some(CallPlan {
                    context,
                    timeout,
                    down,
                    replies: messages,
                    failure,
                    matches_stop,
                }),
            })),
        ))
    }
}
