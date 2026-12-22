//! A callee can deliver a configured value to its caller. Resolve the
//! payload at each call just as for returned maps. Keep self-sends
//! inside a spawned actor separate from messages it can send back.
use super::super::sources::tuple_field;
use super::{ExprKind, Source, Sources, Trace, TypedExpr, pair};
use crate::analysis::{FunctionId, ReplyTag, TimerOperation};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Recipient {
    Local,
    Unknown,
    Function(FunctionId),
    Server(*const TypedExpr),
    Caller(*const TypedExpr, crate::shapes::TypeKey),
    Parameter(usize, Option<usize>),
}

impl Recipient {
    fn of(values: &Sources) -> BTreeSet<Self> {
        values
            .iter()
            .map(|v| match v {
                Source::Spawned(id) => Self::Function(id.clone()),
                Source::Server(site) => Self::Server(*site),
                Source::Caller(site, ty) => Self::Caller(*site, *ty),
                Source::Parameter(index, path) if path.is_empty() => Self::Parameter(*index, None),
                Source::FieldParameter(index, field, path) if path.is_empty() => {
                    Self::Parameter(*index, Some(*field))
                }
                _ => Self::Unknown,
            })
            .collect()
    }
}

// A reference cannot satisfy a literal atom tag, even if both
// messages carry values with identical layouts.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum MessageTag {
    Atom(String),
    Reference,
    Unknown,
}

impl MessageTag {
    pub(super) fn atom(&self) -> Option<&str> {
        match self {
            Self::Atom(name) => Some(name),
            Self::Reference | Self::Unknown => None,
        }
    }
}

pub(super) type Inbox = BTreeMap<MessageTag, Sources>;

#[derive(Default)]
pub(super) struct Deliveries {
    pub(super) receives: bool,
    pub(super) events: super::server::Events,
    pub(super) registered: BTreeMap<String, Sources>,
    pub(super) messages: BTreeMap<(Recipient, MessageTag), Sources>,
}

impl Deliveries {
    pub(super) fn merge(&mut self, other: Self) -> bool {
        let mut changed = other.receives && !self.receives;
        self.receives |= other.receives;
        for (name, values) in other.registered {
            let known = self.registered.entry(name).or_default();
            let before = known.len();
            known.extend(values);
            changed |= known.len() != before;
        }
        for (route, values) in other.events {
            let known = self.events.entry(route).or_default();
            let before = known.len();
            known.extend(values);
            changed |= known.len() != before;
        }
        for (route, values) in other.messages {
            let known = self.messages.entry(route).or_default();
            let before = known.len();
            known.extend(values);
            changed |= known.len() != before;
        }
        changed
    }
}

impl<'a> Trace<'a, '_> {
    // A helper that receives self() as an argument sends locally.
    // A pid captured by a spawned closure still refers to the parent.
    pub(super) fn recipient_argument(
        &mut self,
        recipient: &Recipient,
        inputs: &'a [TypedExpr],
        args: &[Sources],
    ) -> BTreeSet<Recipient> {
        match recipient {
            Recipient::Parameter(i, Some(index)) => {
                let address =
                    inputs
                        .get(*i)
                        .and_then(|e| match &self.literal(e).unwrap_or(e).kind {
                            ExprKind::Tuple(fields) => fields.get(*index),
                            _ => None,
                        });
                self.recipients(address, &super::field(*index, &args[*i]))
            }
            Recipient::Parameter(i, None) => self.recipients(inputs.get(*i), &args[*i]),
            _ => BTreeSet::from([recipient.clone()]),
        }
    }

    fn registered_pids(&mut self, name: &TypedExpr) -> Sources {
        let mut result = Sources::new();
        for tag in self.shapes.exact_atoms(name.ty).into_iter().flatten() {
            self.name_reads.insert(tag.clone());
            for table in [self.registered, &self.sent.registered] {
                if let Some(pids) = table.get(tag) {
                    result.extend(pids.iter().cloned());
                }
            }
        }
        result
    }

    pub(super) fn recipients(
        &mut self,
        pid: Option<&'a TypedExpr>,
        addresses: &Sources,
    ) -> BTreeSet<Recipient> {
        if let Some(e) = pid {
            if matches!(self.literal(e).unwrap_or(e).kind, ExprKind::ActorSelf) {
                return BTreeSet::from([Recipient::Local]);
            }
            if e.ty.is_atom() {
                let pids = self.registered_pids(e);
                if !pids.is_empty() {
                    return Recipient::of(&pids);
                }
            }
        }
        Recipient::of(addresses)
    }
    pub(super) fn delivery(
        &mut self,
        expr: &'a TypedExpr,
        vars: &BTreeMap<u32, Sources>,
        subjects: &[Sources],
    ) -> Option<Sources> {
        let unknown = || Sources::from([Source::Unknown]);
        let (pid, addresses, tag, sent, result) = match &expr.kind {
            ExprKind::ActorRegister { pid, name, direct } => {
                if *direct {
                    self.visit(name, vars, subjects);
                }
                let pids = self.visit(pid, vars, subjects);
                if !*direct {
                    self.visit(name, vars, subjects);
                }
                // Keep all visible registrations. A conditional new
                // binding does not prove the prior one was removed.
                for tag in self.shapes.exact_atoms(name.ty).into_iter().flatten() {
                    self.sent
                        .registered
                        .entry(tag.clone())
                        .or_default()
                        .extend(pids.iter().cloned());
                }
                return Some(unknown());
            }
            ExprKind::ActorWhereis { name, .. } => {
                self.visit(name, vars, subjects);
                let pids = self.registered_pids(name);
                return Some(if pids.is_empty() { unknown() } else { pids });
            }
            ExprKind::ActorSend {
                pid,
                value,
                options,
            } => {
                let addresses = self.visit(pid, vars, subjects);
                let sent = self.visit(value, vars, subjects);
                let result = if let Some(opts) = options {
                    self.visit(opts, vars, subjects);
                    unknown()
                } else {
                    sent.clone()
                };
                (
                    Some(pid.as_ref()),
                    addresses,
                    value.first_tuple_atom(),
                    sent,
                    result,
                )
            }
            ExprKind::ActorTimer(call)
                if matches!(call.operation, TimerOperation::Create { .. }) =>
            {
                let mut args = call.args.iter().map(|arg| self.visit(arg, vars, subjects));
                args.next()?;
                let addresses = args.next()?;
                let sent = args.next()?;
                args.for_each(drop);
                let (tag, sent) =
                    if matches!(call.operation, TimerOperation::Create { wrapped: true, .. }) {
                        (
                            Some("timeout"),
                            tuple_field(2, call.message.map(|ty| ty.canonical_key()), sent),
                        )
                    } else {
                        (call.args[2].first_tuple_atom(), sent)
                    };
                (Some(&call.args[1]), addresses, tag, sent, unknown())
            }
            ExprKind::GenServerReply(reply) => {
                let from = self.visit(&reply.from, vars, subjects);
                let value = self.visit(&reply.value, vars, subjects);
                if reply
                    .routes
                    .iter()
                    .any(|r| !matches!(r.tag, ReplyTag::Plain))
                {
                    for recipient in Recipient::of(&from) {
                        self.sent
                            .events
                            .entry((recipient, super::server::Event::Explicit))
                            .or_default()
                            .extend(value.iter().cloned());
                    }
                }
                let Some(route) = reply
                    .routes
                    .iter()
                    .find(|r| matches!(r.tag, ReplyTag::Plain))
                else {
                    return Some(unknown());
                };
                let addresses = super::field(0, &from);
                let sent = tuple_field(1, Some(route.message.canonical_key()), value);
                let (pid, tag) = match &reply.from.kind {
                    ExprKind::Tuple(parts) if parts.len() == 2 => {
                        (Some(&parts[0]), self.shapes.singleton_atom(parts[1].ty))
                    }
                    _ => (None, None),
                };
                (pid, addresses, tag, sent, unknown())
            }
            ExprKind::ActorSpawn {
                callback,
                body,
                settings,
                ..
            } => {
                self.visit(callback, vars, subjects);
                if let Some(options) = settings {
                    self.visit(&options.option_list, vars, subjects);
                }
                // The lowered invocation reads ActorCallback in place
                // of the actual closure. Its captures belong to this spawn.
                let outer = self.callback;
                self.callback = self.literal(callback);
                let inbox = self.inbox.take();
                let parent = std::mem::take(&mut self.sent);
                let protected = std::mem::take(&mut self.protected);
                self.visit(body, vars, subjects);
                self.protected = protected;
                self.callback = outer;
                self.inbox = inbox;
                let mut child = std::mem::replace(&mut self.sent, parent);
                child.receives = false;
                child
                    .messages
                    .retain(|(target, _), _| !matches!(target, Recipient::Local));
                child
                    .events
                    .retain(|(target, _), _| !matches!(target, Recipient::Local));
                self.sent.merge(child);
                // Preserve the recipient when a pid is passed to a
                // sender, returned by a helper or captured by a relay.
                let mut pids = Sources::new();
                body.walk(&mut |item| {
                    if let ExprKind::Call(id, _) | ExprKind::TailCall { target: id, .. } =
                        &item.kind
                    {
                        pids.insert(Source::Spawned(id.clone()));
                    }
                });
                if matches!(
                    self.shapes.get(expr.ty),
                    Some(crate::shapes::Shape::Tuple(_))
                ) {
                    pids = pair(0, pids);
                }
                return Some(pids);
            }
            _ => return None,
        };
        let tag = tag.map_or(MessageTag::Unknown, |name| {
            MessageTag::Atom(name.to_owned())
        });
        let recipients = self.recipients(pid, &addresses);
        for recipient in recipients {
            if tag.atom() == Some("$gen_call")
                && let ExprKind::ActorSend { value, .. } = &expr.kind
                && let ExprKind::Tuple(parts) = &value.kind
                && let [_, from, _] = parts.as_slice()
                && let ExprKind::Tuple(fields) = &from.kind
                && let [caller, _] = fields.as_slice()
                && matches!(
                    self.literal(caller).unwrap_or(caller).kind,
                    ExprKind::ActorSelf
                )
            {
                let reply = self.read_event((
                    recipient.clone(),
                    super::server::Event::RawReply(value.ty.canonical_key()),
                ));
                self.sent
                    .messages
                    .entry((Recipient::Local, MessageTag::Reference))
                    .or_default()
                    .extend(tuple_field(1, Some(value.ty.canonical_key()), reply));
            }
            self.sent
                .messages
                .entry((recipient, tag.clone()))
                .or_default()
                .extend(sent.iter().cloned());
        }
        Some(result)
    }

    pub(super) fn available(&self) -> impl Iterator<Item = (&MessageTag, &Sources)> {
        self.sent
            .messages
            .iter()
            .filter_map(|((recipient, tag), sources)| {
                (!matches!(recipient, Recipient::Function(_) | Recipient::Server(_)))
                    .then_some((tag, sources))
            })
            .chain(self.inbox.into_iter().flatten())
    }

    pub(super) fn forward(&mut self, id: &FunctionId) {
        self.sent.receives = true;
        let incoming = self
            .available()
            .map(|(tag, values)| (tag.clone(), values.clone()))
            .collect::<Vec<_>>();
        for (tag, values) in incoming {
            self.sent
                .messages
                .entry((Recipient::Function(id.clone()), tag))
                .or_default()
                .extend(values);
        }
    }
}
