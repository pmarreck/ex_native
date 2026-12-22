//! Route OTP inputs by startup site, operation and payload layout.
//! A site is only an identity within this immutable lowered program.
//! Multiple processes created at one site can share possible inputs.
use super::super::sources::Response;
use super::{ExprKind, Source, Sources, Trace, TypedExpr, delivery::Recipient, field, pair};
use crate::analysis::{GenServerStartPlan, RequestKind, ServerRequest};
use crate::shapes::TypeKey;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Event {
    Input(RequestKind, TypeKey),
    Reply(TypeKey),
    Replacement(TypeKey),
    ChangeCode(TypeKey),
    RawReply(TypeKey),
    Explicit,
    Packet(RequestKind),
    Info,
    Continue,
    State,
}
pub(super) type Route = (Recipient, Event);
pub(super) type Events = BTreeMap<Route, Sources>;

// Keep raw packets intact until the request layout is known. An ordinary
// send to the same pid belongs to handle_info/2, never handle_cast/2.
pub(super) fn route_messages(sent: &mut super::delivery::Deliveries) {
    for ((recipient, tag), values) in &sent.messages {
        if !matches!(recipient, Recipient::Server(_)) {
            continue;
        }
        let event = match tag.atom() {
            Some("$gen_cast") => Event::Packet(RequestKind::Cast),
            Some("$gen_call") => Event::Packet(RequestKind::Call),
            _ => Event::Info,
        };
        sent.events
            .entry((recipient.clone(), event))
            .or_default()
            .extend(values.iter().cloned());
    }
}

fn capture_matches(
    shapes: &crate::shapes::Shapes,
    alternative: crate::analysis::Type,
    source: &Source,
) -> bool {
    use crate::shapes::Shape;
    match source {
        Source::Guarded(_, inner) => capture_matches(shapes, alternative, inner),
        Source::TupleField(_, Some(layout), _) => {
            match (shapes.get(alternative), shapes.get(layout.ty())) {
                (Some(Shape::Closure { id, .. }), Some(Shape::Closure { id: actual, .. })) => {
                    id == actual
                }
                (Some(Shape::Function { .. }), Some(Shape::Closure { .. })) => false,
                _ => true,
            }
        }
        _ => true,
    }
}

// Bound deferred projections by the actual tuple depth of the call
// result. Shared sublayouts are visited once. A recursive edge cannot
// add another field to a pending summary on every iteration.
fn reply_depth(
    shapes: &crate::shapes::Shapes,
    ty: TypeKey,
    depths: &mut BTreeMap<TypeKey, usize>,
) -> usize {
    if let Some(&depth) = depths.get(&ty) {
        return depth;
    }
    depths.insert(ty, 0);
    let depth = shapes
        .alternatives(&ty.ty())
        .iter()
        .map(|&part| match shapes.get(part) {
            Some(crate::shapes::Shape::Tuple(fields)) => {
                1 + fields
                    .iter()
                    .map(|field| reply_depth(shapes, field.canonical_key(), depths))
                    .max()
                    .unwrap_or_default()
            }
            _ => 0,
        })
        .max()
        .unwrap_or_default();
    depths.insert(ty, depth);
    depth
}

impl<'a> Trace<'a, '_> {
    fn packet(&mut self, target: Recipient, kind: RequestKind, ty: TypeKey) -> Sources {
        use crate::shapes::Shape;
        let (packet, index) = if kind.is_call() {
            (RequestKind::Call, 2)
        } else {
            (kind, 1)
        };
        let mut packets = self.read_event((target.clone(), Event::Packet(packet)));
        packets.retain(|source| {
            let Source::TupleField(_, Some(layout), _) = source else {
                return true;
            };
            let Some(Shape::Tuple(parts)) = self.shapes.get(layout.ty()) else {
                return true;
            };
            let Some(&payload) = parts.get(index) else {
                return false;
            };
            if parts.len() != index + 1 || !self.shapes.same_repr(payload, ty.ty()) {
                return false;
            }
            if let Some(Shape::Tuple(fields)) = self.shapes.get(payload)
                && let Some(first) = fields.first()
                && let Some(tag) = self.shapes.singleton_atom(*first)
            {
                return self.shapes.may_have_tuple_tag(ty.ty(), ty.ty(), tag);
            }
            true
        });
        if kind.is_call() && !packets.is_empty() {
            // The sender knows the wire layout. The callback knows
            // the tagged request layout. Bridge both for explicit and
            // ordinary replies without consuming the mailbox message.
            let reply = self.read_event((target.clone(), Event::Reply(ty)));
            for value in &packets {
                if let Source::TupleField(2, Some(layout), _) = value {
                    self.sent
                        .events
                        .entry((target.clone(), Event::RawReply(*layout)))
                        .or_default()
                        .extend(reply.iter().cloned());
                }
            }
        }
        field(index, &packets)
    }

    fn save_outcome(
        &mut self,
        target: &Recipient,
        reply: Option<TypeKey>,
        outcome: &crate::analysis::ServerOutcome,
        result: &Sources,
    ) {
        let mut save = |event, values: Sources| {
            self.sent
                .events
                .entry((target.clone(), event))
                .or_default()
                .extend(values);
        };
        for &member in self.shapes.alternatives(&outcome.result) {
            let Some(crate::shapes::Shape::Tuple(fields)) = self.shapes.get(member) else {
                continue;
            };
            let tag = |name: &str| {
                outcome.tag.as_deref().is_none_or(|t| t == name)
                    && self.shapes.may_have_tuple_tag(outcome.result, member, name)
            };
            if let Some(ty) = reply {
                if matches!(fields.len(), 3 | 4) && tag("reply") {
                    save(Event::Reply(ty), field(1, result));
                    save(Event::State, field(2, result));
                    if fields.len() == 4 {
                        save(Event::Continue, field(1, &field(3, result)));
                    }
                }
                if fields.len() == 4 && tag("stop") {
                    save(Event::Reply(ty), field(2, result));
                }
            }
            if matches!(fields.len(), 2 | 3) && tag("noreply") {
                save(Event::State, field(1, result));
                if fields.len() == 3 {
                    save(Event::Continue, field(1, &field(2, result)));
                }
            }
        }
    }

    pub(super) fn read_event(&mut self, key: Route) -> Sources {
        self.event_reads.insert(key.clone());
        self.events.get(&key).cloned().unwrap_or_default()
    }

    pub(super) fn response(
        &mut self,
        recipient: Recipient,
        response: Response,
        depth: usize,
    ) -> Sources {
        match recipient {
            Recipient::Parameter(arg, pid_field) => Sources::from([Source::Pending(
                super::super::sources::Pending {
                    arg,
                    pid_field,
                    response,
                    reply_fields: Vec::new(),
                    depth,
                },
                Vec::new(),
            )]),
            other => self.read_event((
                other,
                match response {
                    Response::Call(ty) => Event::Reply(ty),
                    Response::Replacement(ty) => Event::Replacement(ty),
                    Response::ChangeCode(ty) => Event::ChangeCode(ty),
                    Response::State => Event::State,
                },
            )),
        }
    }

    pub(super) fn request(
        &mut self,
        expr: &'a TypedExpr,
        request: &'a ServerRequest,
        vars: &BTreeMap<u32, Sources>,
        subjects: &[Sources],
    ) -> Sources {
        let destination = self.visit(&request.destination, vars, subjects);
        let payload = self.visit(&request.payload, vars, subjects);
        for child in expr.children() {
            if !std::ptr::eq(child, &request.destination) && !std::ptr::eq(child, &request.payload)
            {
                self.visit(child, vars, subjects);
            }
        }
        let ty = request.payload.ty.canonical_key();
        let mut reply = Sources::new();
        for recipient in self.recipients(Some(&request.destination), &destination) {
            if request.kind.is_call()
                || matches!(
                    request.kind,
                    RequestKind::GetState | RequestKind::ReplaceState | RequestKind::ChangeCode
                )
            {
                // A synchronous self-call exits before the request is sent.
                if recipient == Recipient::Local {
                    continue;
                }
                let depth = if matches!(recipient, Recipient::Parameter(..)) {
                    reply_depth(self.shapes, expr.ty.canonical_key(), &mut BTreeMap::new())
                } else {
                    0
                };
                if request.kind == RequestKind::GetState {
                    reply.extend(self.response(recipient, Response::State, depth));
                    continue;
                }
                let output = if request.kind == RequestKind::ReplaceState {
                    Response::Replacement(ty)
                } else if request.kind == RequestKind::ChangeCode {
                    Response::ChangeCode(ty)
                } else {
                    Response::Call(ty)
                };
                reply.extend(self.response(recipient.clone(), output, depth));
            }
            self.sent
                .events
                .entry((recipient, Event::Input(request.kind, ty)))
                .or_default()
                .extend(payload.iter().cloned());
        }
        if reply.is_empty() {
            reply.insert(Source::Unknown);
        }
        reply
    }

    // The system callback is lowered to a protected invocation for
    // each callable alternative. A failure leaves the prior state
    // intact. Only a successful invocation supplies {:ok, new_state}.
    fn replace_state(
        &mut self,
        target: &Recipient,
        ty: TypeKey,
        call: &'a TypedExpr,
        function: Sources,
        state: &Sources,
        vars: &BTreeMap<u32, Sources>,
    ) {
        let mut branch = |expr: &'a TypedExpr, checks: &[super::MatchCheck]| {
            let ExprKind::TryHandle {
                body,
                success: Some(success),
                ..
            } = &expr.kind
            else {
                return;
            };
            // A capture slot belongs to one function. The other
            // alternative can use the same index for unrelated data.
            let mut selected = function.clone();
            for check in checks {
                if let super::MatchCheck::Variant { value, member, .. } = check {
                    let alternative = self.shapes.alternatives(&value.ty)[*member];
                    selected.retain(|s| capture_matches(self.shapes, alternative, s));
                }
            }
            let prior = self.replacement.replace([selected.clone(), state.clone()]);
            let value = self.visit(body, vars, std::slice::from_ref(&selected));
            self.replacement = prior;
            self.sent
                .events
                .entry((target.clone(), Event::State))
                .or_default()
                .extend(value.iter().cloned());
            let reply = match self.shapes.get(success.ty) {
                Some(crate::shapes::Shape::Tuple(parts)) => {
                    parts.get(1).map(|part| part.canonical_key())
                }
                _ => None,
            };
            let wrapped = super::super::sources::tuple_field(1, reply, value);
            self.sent
                .events
                .entry((target.clone(), Event::Replacement(ty)))
                .or_default()
                .extend(wrapped);
        };
        if let ExprKind::Case { clauses, .. } = &call.kind {
            for clause in clauses {
                branch(&clause.body, &clause.checks);
            }
        } else {
            branch(call, &[]);
        }
    }

    // OTP accepts a thrown callback result just like a returned one.
    // A callback's throw belongs only to this invocation. An exit
    // cannot provide a successful reply or the next state.
    fn callback_result(&mut self, invoke: impl FnOnce(&mut Self) -> Sources) -> Sources {
        let outer = std::mem::take(&mut self.protected);
        let mut values = invoke(self);
        if let Some(thrown) = self
            .protected
            .escaping
            .remove(&crate::analysis::TransferKind::Throw)
        {
            values.extend(thrown);
        }
        self.protected = outer;
        values
    }

    pub(super) fn server(
        &mut self,
        expr: &'a TypedExpr,
        plan: &'a GenServerStartPlan,
        vars: &BTreeMap<u32, Sources>,
        subjects: &[Sources],
    ) -> Sources {
        let site = std::ptr::from_ref(expr);
        let target = Recipient::Server(site);
        let pid = Sources::from([Source::Server(site)]);
        let start = self.visit(&plan.argument, vars, subjects);
        if let Some(name) = &plan.options.name
            && plan.options.directory.is_none()
        {
            for tag in self.shapes.exact_atoms(name.ty).into_iter().flatten() {
                self.sent
                    .registered
                    .entry(tag.clone())
                    .or_default()
                    .extend(pid.clone());
            }
        }
        let mut delegated = BTreeSet::from([
            std::ptr::from_ref(&plan.argument),
            std::ptr::from_ref(&plan.init),
        ]);
        // Option expressions run in the caller, before the new actor
        // starts. A throw here can reach a catch around start/3.
        for option in plan.options.name.iter().chain(&plan.options.timeout) {
            self.visit(option, vars, subjects);
            delegated.insert(std::ptr::from_ref(option));
        }
        // Server-local casts target this child. Keep caller effects outside
        // the substitution, including any casts in the startup argument.
        let outer = std::mem::take(&mut self.sent.events);
        let messages = std::mem::take(&mut self.sent.messages);
        // A catch around start cannot intercept a callback's throw.
        let protected = std::mem::take(&mut self.protected);
        let initial = self.callback_result(|trace| match &plan.init.kind {
            ExprKind::Call(id, args) if matches!(args.as_slice(), [arg] if matches!(arg.kind, ExprKind::ActorCallback)) => {
                trace.call(
                    id,
                    std::slice::from_ref(&plan.argument),
                    &[start],
                    &plan.init,
                )
            }
            _ => trace.visit(&plan.init, vars, subjects),
        });
        let mut state = field(1, &initial);
        // A query can run before any callback. Publish init/1's state
        // alongside callback updates for this particular startup site.
        if plan.state_query.is_some() {
            self.sent
                .events
                .entry((target.clone(), Event::State))
                .or_default()
                .extend(state.iter().cloned());
        }
        state.extend(self.read_event((target.clone(), Event::State)));
        for callback in &plan.callbacks {
            let kind = callback.request.kind;
            if kind == RequestKind::ReplaceState {
                let invocation = &callback.invocation;
                delegated.insert(std::ptr::from_ref(invocation));
                let ty = callback.request.payload;
                let input = self.read_event((target.clone(), Event::Input(kind, ty)));
                if !input.is_empty() {
                    self.replace_state(&target, ty, invocation, input, &state, vars);
                }
                continue;
            }
            if kind == RequestKind::ChangeCode {
                let call = &callback.invocation;
                let ExprKind::Call(id, inputs) = &call.kind else {
                    continue;
                };
                delegated.insert(std::ptr::from_ref(call));
                let ty = callback.request.payload;
                let command = self.read_event((target.clone(), Event::Input(kind, ty)));
                if !command.is_empty() {
                    // ServerControl calls the running module. The module
                    // field of the command is ordinary user data.
                    let module = self.visit(&inputs[0], vars, subjects);
                    let mode = Sources::from([Source::Unknown]);
                    let result =
                        self.call(id, inputs, &[module, command, state.clone(), mode], call);
                    for (event, index) in [(Event::ChangeCode(ty), 1), (Event::State, 2)] {
                        self.sent
                            .events
                            .entry((target.clone(), event))
                            .or_default()
                            .extend(field(index, &result));
                    }
                }
                continue;
            }
            if !kind.is_call() && kind != RequestKind::Cast {
                continue;
            }
            let call = &callback.invocation;
            let ExprKind::Call(id, inputs) = &call.kind else {
                continue;
            };
            delegated.insert(std::ptr::from_ref(call));
            let ty = callback.request.payload;
            let mut payload = self.read_event((target.clone(), Event::Input(kind, ty)));
            payload.extend(self.packet(target.clone(), kind, ty));
            let args = inputs
                .iter()
                .enumerate()
                .map(|(i, _)| {
                    if i == 0 {
                        payload.clone()
                    } else if i + 1 == inputs.len() {
                        state.clone()
                    } else {
                        Sources::from([Source::Caller(site, ty)])
                    }
                })
                .collect::<Vec<_>>();
            let result = self.callback_result(|trace| trace.call(id, inputs, &args, call));
            self.save_outcome(
                &target,
                kind.is_call().then_some(ty),
                &callback.outcome,
                &result,
            );
        }
        if let Some(actions) = &plan.actions {
            for (action, event) in [
                (&actions.continued, Event::Continue),
                (&actions.received, Event::Info),
            ] {
                let Some(action) = action else { continue };
                let call = &action.invocation;
                let ExprKind::Call(id, inputs) = &call.kind else {
                    continue;
                };
                delegated.insert(std::ptr::from_ref(call));
                let mut data = self.read_event((target.clone(), event));
                if event == Event::Continue {
                    data.extend(field(1, &field(2, &initial)));
                }
                let result = self
                    .callback_result(|trace| trace.call(id, inputs, &[data, state.clone()], call));
                self.save_outcome(&target, None, &action.outcome, &result);
            }
        }
        for ((recipient, tag), values) in std::mem::replace(&mut self.sent.messages, messages) {
            let receiver = if recipient == Recipient::Local {
                target.clone()
            } else {
                recipient
            };
            self.sent
                .messages
                .entry((receiver, tag))
                .or_default()
                .extend(values);
        }
        for ((recipient, event), values) in std::mem::replace(&mut self.sent.events, outer) {
            let receiver = if recipient == Recipient::Local {
                target.clone()
            } else {
                recipient
            };
            self.sent
                .events
                .entry((receiver, event))
                .or_default()
                .extend(values);
        }
        for child in expr.children() {
            if !delegated.contains(&std::ptr::from_ref(child)) {
                self.visit(child, vars, subjects);
            }
        }
        self.protected = protected;
        pair(1, pid)
    }
}
