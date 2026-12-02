// The actor runtime side of GenServer. Compiler-generated callbacks
// translate typed Elixir values to the runtime protocol.

use super::{Actor, ActorId, ActorReference, Deadline, DownMessage, ExitMessage, ExitReason, RegisterError};
use std::future::Future;
use std::io;
use std::pin::Pin;
use tokio::sync::oneshot;

pub enum Init<S, R> {
    Ready(S),
    Ignore,
    Reject(R),
}

pub enum Start<R> {
    Ready(ActorId),
    Ignore,
    Reject(R),
    Taken(ActorId),
    UndefinedName,
}

enum Acknowledgment {
    Ready,
    Ignore,
    Reject,
    Taken(ActorId),
}

type Callback<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

pub async fn start<M, R, D, S>(
    parent: &Actor<M, R, D>,
    name: Option<&'static str>,
    link: Option<ExitMessage<M, R>>,
    init: impl for<'a> FnOnce(&'a Actor<M, R, D>) -> Callback<'a, Init<S, R>> + Send + 'static,
    run: impl for<'a> FnOnce(&'a Actor<M, R, D>, S) -> Callback<'a, ()> + Send + 'static,
) -> io::Result<Start<R>>
where
    M: Send + 'static,
    R: ExitReason,
    D: Default + Send + Sync + 'static,
    S: Send + 'static,
{
    if name == Some("undefined") {
        return Ok(Start::UndefinedName);
    }
    let parent_id = parent.pid();
    let (ready, acknowledged) = oneshot::channel();
    let (pid, completed) = parent.spawn_confirmed(
        move |child| async move {
            if let Some(name) = name.filter(|&name| name != "nil")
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
                Init::Ignore => Acknowledgment::Ignore,
                Init::Reject(reason) => {
                    child.mark_exit(reason);
                    Acknowledgment::Reject
                }
            };
            child.unlink(parent_id);
            let _ = ready.send(result);
        },
        link,
    )?;
    let startup = acknowledged.await;
    if matches!(startup, Ok(Acknowledgment::Ready)) {
        return Ok(Start::Ready(pid));
    }

    // A failed start returns only after the child releases its name and
    // delivers all terminal notifications. The next start may reuse it.
    let reason = completed.await.map_err(io::Error::other)?;
    Ok(match startup {
        Ok(Acknowledgment::Ignore) => Start::Ignore,
        Ok(Acknowledgment::Taken(owner)) => Start::Taken(owner),
        Ok(Acknowledgment::Reject) | Err(_) => Start::Reject(reason),
        Ok(Acknowledgment::Ready) => unreachable!("successful startup already returned"),
    })
}

pub enum Call<V, R> {
    Reply(V),
    Exit(R),
    Timeout,
    CallingSelf,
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
    let Some(server) = server else { return Ok(Call::Exit(R::atom("noproc"))) };
    if server == caller.pid() {
        return Ok(Call::CallingSelf);
    }
    let reference = caller.monitor_call(server, protocol.down)?;
    caller.post(server, request(caller.pid(), reference));
    let outcome = caller
        .receive(Deadline::after(milliseconds), |message| (protocol.select)(message, reference))
        .await;
    caller.demonitor(reference);
    caller.flush_monitor(|message| (protocol.select)(message, reference).is_some());
    Ok(outcome.unwrap_or(Call::Timeout))
}

pub fn reply<M, R: ExitReason, D: Default>(
    sender: &Actor<M, R, D>,
    caller: ActorId,
    reference: ActorReference,
    response: M,
) {
    sender.post_call_reply(caller, reference, response);
}

pub enum Next<C> {
    Receive(Option<u64>),
    Continue(C),
}

pub fn report(
    name: Option<String>,
    reason: String,
    message: impl FnOnce() -> String,
    state: impl FnOnce() -> String,
) {
    if matches!(reason.as_str(), ":normal" | ":shutdown") || reason.starts_with("{:shutdown, ") {
        return;
    }
    let name = name.as_deref().unwrap_or("<local PID>");
    eprintln!(
        "GenServer {name} terminating\n** (stop) {reason}\nLast message: {}\nState: {}",
        message(),
        state(),
    );
}

pub enum Event<M, C> {
    Message(M),
    Timeout,
    Continue(C),
}

pub struct FinalReply<M> {
    pub caller: ActorId,
    pub reference: ActorReference,
    pub response: M,
}

pub enum Step<S, C, R, M> {
    Next(S, Next<C>),
    Stop {
        reason: R,
        state: S,
        reply: Option<FinalReply<M>>,
    },
}

impl<S, C, R, M> Step<S, C, R, M> {
    pub fn stop(reason: R, state: S) -> Self {
        Self::Stop { reason, state, reply: None }
    }
}

pub async fn serve<M, R, D, S, C>(
    actor: &Actor<M, R, D>,
    mut state: S,
    mut next: Next<C>,
    mut dispatch: impl for<'a> FnMut(&'a Actor<M, R, D>, Event<M, C>, S) -> Callback<'a, Step<S, C, R, M>>,
    terminate: impl for<'a> FnOnce(&'a Actor<M, R, D>, R, S) -> Callback<'a, R>,
) where
    M: Clone,
    R: ExitReason,
    D: Default,
{
    loop {
        let event = match next {
            Next::Receive(milliseconds) => actor
                .receive(Deadline::after(milliseconds), |message| Some(message.clone()))
                .await
                .map_or(Event::Timeout, Event::Message),
            Next::Continue(continuation) => Event::Continue(continuation),
        };
        match dispatch(actor, event, state).await {
            Step::Next(new_state, new_action) => {
                state = new_state;
                next = new_action;
            }
            Step::Stop { reason, state, reply: final_reply } => {
                let reason = terminate(actor, reason, state).await;
                if let Some(FinalReply { caller, reference, response }) = final_reply {
                    reply(actor, caller, reference, response);
                }
                actor.mark_exit(reason);
                return;
            }
        }
    }
}
