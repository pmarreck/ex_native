// The actor runtime side of GenServer. Compiler-generated callbacks
// translate typed Elixir values to the runtime protocol.

use super::Actor;
use super::ActorId;
use super::ActorReference;
use super::Deadline;
use super::DownMessage;
use super::ExitMessage;
use super::ExitReason;
use super::RegisterError;
use super::ShutdownReason;
use std::future::Future;
use std::io;
use std::pin::Pin;
use tokio::sync::oneshot;

#[allow(dead_code, reason = "each server starts with only some results")]
pub enum Init<S, R, Owner> {
    Occupied(Owner),
    Ready(S),
    Ignore,
    Reject(R),
}

pub enum Start<R, Owner = ()> {
    Occupied(Owner),
    Ready(ActorId, Option<ActorReference>),
    Ignore,
    Reject(R),
    Taken(ActorId),
    UndefinedName,
}

#[allow(dead_code, reason = "each program starts its servers in only some ways")]
pub enum Relation<M, R> {
    Unlinked,
    Linked(ExitMessage<M, R>),
    Monitored(DownMessage<M, R>, fn(&M, ActorReference) -> bool),
}

enum Acknowledgment<Owner> {
    Occupied(Owner),
    Ready,
    Ignore,
    Reject,
    Taken(ActorId),
}

type Callback<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

// Detach before killing the initializer. A failed start_link must not
// kill the caller, even if the child has enabled exit trapping.
pub(super) async fn cancel_start<M, R: ExitReason, D: Default>(
    parent: &Actor<M, R, D>,
    pid: ActorId,
    completed: oneshot::Receiver<R>,
) -> io::Result<R> {
    parent.unlink(pid);
    parent.exit_signal(pid, R::atom("kill"), |_, _| unreachable!("kill cannot be trapped")).await;
    // Wait for name removal and monitor delivery before returning.
    completed.await.map_err(io::Error::other)
}

// OTP checks registration before spawning or validating the timeout.
// The child still registers atomically to handle competing starts.
pub fn registered<M, R: ExitReason, D: Default>(
    parent: &Actor<M, R, D>,
    name: Option<&'static str>,
) -> Option<Start<R>> {
    match name? {
        "undefined" => Some(Start::UndefinedName),
        name => parent.whereis(name).map(Start::Taken),
    }
}

pub async fn start<M, R, D, S, Owner: Send + 'static>(
    parent: &Actor<M, R, D>,
    name: Option<&'static str>,
    relation: Relation<M, R>,
    timeout: Option<u64>,
    init: impl for<'a> FnOnce(&'a Actor<M, R, D>) -> Callback<'a, Init<S, R, Owner>> + Send + 'static,
    run: impl for<'a> FnOnce(&'a Actor<M, R, D>, S) -> Callback<'a, ()> + Send + 'static,
) -> io::Result<Start<R, Owner>>
where
    M: Send + 'static,
    R: ExitReason,
    D: Default + Send + Sync + 'static,
    S: Send + 'static,
{
    let parent_id = parent.pid();
    let (ready, acknowledged) = oneshot::channel();
    // Install the monitor as part of spawning. An initializer can send
    // its acknowledgment and exit before the parent gets scheduled.
    let (mode, monitor) = match relation {
        Relation::Unlinked => (super::SpawnMode::Unlinked, None),
        Relation::Linked(link) => (super::SpawnMode::Linked(link), None),
        Relation::Monitored(down, matches) => {
            let reference = parent.make_ref()?;
            (super::SpawnMode::Monitored(reference, down), Some((reference, matches)))
        }
    };
    let (confirm_exit, completed) = oneshot::channel();
    let pid = parent.spawn_task(
        #[cfg(feature = "actor-location")] None,
        move |child| async move {
            if let Some(name) = name
                && let Err(error) = child.register_server(name)
            {
                child.unlink(parent_id);
                let result = if let RegisterError::Taken(owner) = error {
                    Acknowledgment::Taken(owner)
                } else {
                    child.mark_exit(R::atom("error"));
                    Acknowledgment::Reject
                };
                let _ = ready.send(result);
                return;
            }
            let result = match init(&child).await {
                Init::Ready(state) => {
                    let _ = ready.send(Acknowledgment::Ready);
                    run(&child, state).await;
                    return;
                }
                Init::Occupied(owner) => Acknowledgment::Occupied(owner),
                Init::Ignore => Acknowledgment::Ignore,
                Init::Reject(reason) => {
                    child.mark_exit(reason);
                    Acknowledgment::Reject
                }
            };
            child.unlink(parent_id);
            let _ = ready.send(result);
        },
        mode, Some(confirm_exit),
    )?;
    // Confirmation follows monitor delivery. Only consume this failed
    // startup’s notification, leaving unrelated monitors undisturbed.
    let flush = || {
        if let Some((reference, matches)) = monitor {
            parent.flush_monitor(|message| matches(message, reference));
        }
    };
    let startup = match timeout {
        None => acknowledged.await,
        Some(ms) => match tokio::time::timeout(std::time::Duration::from_millis(ms), acknowledged).await {
            Ok(result) => result,
            Err(_) => {
                cancel_start(parent, pid, completed).await?;
                flush();
                return Ok(Start::Reject(R::atom("timeout")));
            }
        },
    };
    if matches!(startup, Ok(Acknowledgment::Ready)) {
        return Ok(Start::Ready(pid, monitor.map(|(reference, _)| reference)));
    }

    // A failed start returns only after the child releases its name and
    // delivers all terminal notifications. The next start may reuse it.
    let reason = completed.await.map_err(io::Error::other)?;
    flush();
    Ok(match startup {
        Ok(Acknowledgment::Occupied(owner)) => Start::Occupied(owner),
        Ok(Acknowledgment::Ignore) => Start::Ignore,
        Ok(Acknowledgment::Taken(owner)) => Start::Taken(owner),
        Ok(Acknowledgment::Reject) | Err(_) => Start::Reject(reason),
        Ok(Acknowledgment::Ready) => unreachable!("successful startup already returned"),
    })
}

pub enum Call<V, R> {
    Reply(V),
    UnexpectedReply,
    Exit(R),
    Timeout,
    CallingSelf,
    InvalidTimeout,
    Missing,
}

pub struct CallProtocol<M, V, R> {
    pub down: DownMessage<M, R>,
    pub select: fn(&M, ActorReference) -> Option<Call<V, R>>,
}

pub async fn call<M, V, R, D>(
    caller: &Actor<M, R, D>,
    server: Option<ActorId>,
    milliseconds: Option<u64>,
    request: impl FnOnce(ActorId, ActorReference) -> M,
    protocol: CallProtocol<M, V, R>,
) -> io::Result<Call<V, R>>
where
    M: Clone,
    R: ExitReason,
    D: Default,
{
    let Some(server) = server else { return Ok(Call::Missing) };
    if server == caller.pid() {
        return Ok(Call::CallingSelf);
    }
    let request = caller.monitor_call(server, protocol.down, request)?;
    // gen:call validates the receive range after dispatch. The monitor
    // is still active, so a later reply remains observable by the caller.
    if milliseconds.is_some_and(|ms| ms > u64::from(u32::MAX)) {
        return Ok(Call::InvalidTimeout);
    }
    let Some(reference) = request else {
        return Ok(Call::Missing);
    };
    let outcome = caller
        .receive(Deadline::after(milliseconds), |message| (protocol.select)(message, reference))
        .await;
    caller.demonitor(reference);
    caller.flush_monitor(|message| (protocol.select)(message, reference).is_some());
    match outcome {
        Some(Call::UnexpectedReply) => Err(unexpected_reply()),
        other => Ok(other.unwrap_or(Call::Timeout)),
    }
}

fn unexpected_reply() -> io::Error {
    io::Error::other("ExNative compiler error: unexpected GenServer reply layout")
}

pub fn reply<M, R: ExitReason, D: Default>(
    sender: &Actor<M, R, D>,
    caller: ActorId,
    reference: ActorReference,
    response: M,
) {
    sender.post_call_reply(caller, reference, response);
}

#[allow(dead_code, reason = "only some servers continue after a callback")]
pub enum Next<C> {
    Receive(Option<u64>),
    Continue(C),
}

pub enum Event<M, C> {
    Message(M),
    Timeout,
    Continue(C),
}

#[allow(dead_code, reason = "each server is called in only some ways")]
pub enum ReplyTarget {
    Reference(ActorId, ActorReference),
    Tagged(ActorId),
    #[cfg(feature = "actor-aliases")]
    Alias(ActorReference),
}

impl ReplyTarget {
    pub fn deliver<M, R: ExitReason, D: Default>(self, actor: &Actor<M, R, D>, response: M) {
        match self {
            Self::Reference(pid, reference) => reply(actor, pid, reference, response),
            Self::Tagged(pid) => { actor.post(pid, response); }
            #[cfg(feature = "actor-aliases")]
            Self::Alias(reference) => actor.post_alias(reference, response, false),
        }
    }
}

pub struct FinalReply<M> {
    pub target: ReplyTarget,
    pub response: M,
}

#[allow(dead_code, reason = "only some servers answer system messages")]
pub enum Step<S, C, R, M> {
    Next(S, Next<C>),
    /// Leave the active receive timeout intact. A query preserves the
    /// current mode. Suspend and resume set it, even on repeated calls.
    System(S, Option<bool>),
    Stop {
        reason: R,
        state: S,
        reply: Option<FinalReply<M>>,
        last_message: Option<(String, Option<ActorId>)>,
        banner: Option<String>,
    },
}

impl<S, C, R, M> Step<S, C, R, M> {
    // Only a stop needs the original request. A terminate callback can
    // turn even a normal stop into a failure that must report that request.
    pub fn with_message(mut self, has_terminate: bool, from: Option<ActorId>, describe: impl FnOnce() -> String) -> Self
    where
        R: ShutdownReason,
    {
        if let Self::Stop { reason, last_message, .. } = &mut self
            && (has_terminate || !reason.is_shutdown())
        {
            *last_message = Some((describe(), from));
        }
        self
    }

    pub fn stop(reason: R, state: S) -> Self {
        Self::Stop { reason, state, reply: None, last_message: None, banner: None }
    }

    pub fn failure(banner: String, reason: R, state: S) -> Self {
        Self::Stop { reason, state, reply: None, last_message: None, banner: Some(banner) }
    }
}

pub async fn serve<M, R, D, S, C>(
    actor: &Actor<M, R, D>,
    mut state: S,
    mut next: Next<C>,
    system_message: impl Fn(&M) -> bool,
    mut dispatch: impl for<'a> FnMut(&'a Actor<M, R, D>, Event<M, C>, S, bool) -> Callback<'a, Step<S, C, R, M>>,
    terminate: impl for<'a> FnOnce(&'a Actor<M, R, D>, R, S, Option<(String, Option<ActorId>)>, Option<String>) -> Callback<'a, R>,
) where
    M: Clone,
    R: ExitReason,
    D: Default,
{
    let mut suspended = false;
    loop {
        let (event, wait) = match next {
            Next::Receive(milliseconds) => {
                // Select in the mailbox so deferred messages stay in order
                // and keep their place relative to subsequent sends.
                let deadline = Deadline::after(if suspended { None } else { milliseconds });
                let selected = actor.receive(deadline, |message| {
                    (!suspended || system_message(message)).then(|| message.clone())
                }).await;
                (selected.map_or(Event::Timeout, Event::Message), milliseconds)
            }
            Next::Continue(continuation) => (Event::Continue(continuation), None),
        };
        match dispatch(actor, event, state, suspended).await {
            Step::System(current, mode) => {
                state = current;
                suspended = mode.unwrap_or(suspended);
                next = Next::Receive(wait);
            }
            Step::Next(new_state, new_action) => {
                state = new_state;
                next = new_action;
            }
            Step::Stop { reason, state, reply: final_reply, last_message, banner } => {
                let reason = terminate(actor, reason, state, last_message, banner).await;
                if let Some(FinalReply { target, response }) = final_reply {
                    target.deliver(actor, response);
                }
                actor.mark_exit(reason);
                return;
            }
        }
    }
}

// Send before waiting. Index each call by its monitor identity, so out-of-order
// replies can be consumed immediately without rescanning all earlier replies.
// Node positions, including duplicates, determine the order of both outputs.
pub async fn multi_call<M: Clone, V, R: ExitReason, D: Default>(
    caller: &Actor<M, R, D>,
    nodes: impl Iterator<Item = &'static str>,
    server: Option<ActorId>,
    milliseconds: Option<u64>,
    request: impl Fn(ActorId, ActorReference) -> M,
    protocol: CallProtocol<M, V, R>,
    tag: fn(&M) -> Option<ActorReference>,
) -> io::Result<(Vec<(&'static str, V)>, Vec<&'static str>)> {
    let deadline = Deadline::after(milliseconds);
    let mut slots = Vec::new();
    let mut pending = std::collections::BTreeMap::new();
    let mut failed = None;
    for node in nodes {
        if let Some(pid) = server
            && node == "nonode@nohost"
        {
            match caller.monitor_call(pid, protocol.down, &request) {
                Ok(Some(reference)) => {
                    pending.insert(reference.reference_identity(), (reference, slots.len()));
                }
                Ok(None) => (),
                Err(error) => {
                    failed = Some(error);
                    break;
                }
            }
        }
        slots.push((node, None));
    }
    while failed.is_none() && !pending.is_empty() {
        let outcome = caller.receive(deadline, |message| {
            let reference = tag(message)?;
            let (_, index) = *pending.get(&reference.reference_identity())?;
            Some((index, reference, (protocol.select)(message, reference)?))
        }).await;
        let Some((index, reference, response)) = outcome else { break };
        pending.remove(&reference.reference_identity());
        caller.demonitor(reference);
        match response {
            Call::Reply(value) => slots[index].1 = Some(value),
            Call::UnexpectedReply => failed = Some(unexpected_reply()),
            _ => {}
        }
    }
    // A partial dispatch and a timeout both revoke outstanding requests
    // before dropping any notifications that raced with cancellation.
    for &(reference, _) in pending.values() {
        caller.demonitor(reference);
    }
    if !pending.is_empty() {
        loop {
            let mut removed = false;
            caller.flush_monitor(|message| {
                removed = tag(message).is_some_and(|r| pending.contains_key(&r.reference_identity()));
                removed
            });
            if !removed { break; }
        }
    }
    if let Some(error) = failed {
        return Err(error);
    }
    let mut replies = Vec::new();
    let mut unavailable = Vec::new();
    for (node, result) in slots {
        match result {
            Some(value) => replies.push((node, value)),
            None => unavailable.push(node),
        }
    }
    Ok((replies, unavailable))
}
