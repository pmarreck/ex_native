use super::{Actor, ActorId, ActorReference, Deadline, ExitReason, RegisterError};
use std::collections::VecDeque;
use std::future::Future;
use std::io;
use std::ops::Range;
use std::pin::Pin;
use tokio::sync::oneshot;
use tokio::time::Instant;

pub enum Restart {
    Permanent,
    Transient,
    Temporary,
}

pub enum Strategy {
    OneForOne,
    OneForAll,
    RestForOne,
}

#[derive(Clone, Copy)]
pub enum Shutdown {
    BrutalKill,
    Graceful(Option<u64>),
}

impl Shutdown {
    // A returned child map can lose either field independently.
    // OTP treats an absent type as a worker.
    pub fn for_child(explicit: Option<Self>, supervisor: bool) -> Self {
        explicit.unwrap_or(Self::Graceful((!supervisor).then_some(5000)))
    }
}

pub struct Options {
    pub strategy: Strategy,
    pub max_restarts: usize,
    pub max_seconds: u64,
}

#[derive(Clone)]
pub struct Signals<M, R> {
    pub take_stop: fn(&M) -> Option<Stop<M, R>>,
    pub exit: fn(ActorId, R) -> M,
    pub down: fn(ActorReference, ActorId, R) -> M,
    pub take_exit: fn(&M) -> Option<(ActorId, R)>,
    pub matches_down: fn(&M, ActorReference) -> bool,
    pub is_shutdown: fn(&R) -> bool,
}
pub struct Stop<M, R> {
    pub reason: R,
    pub reply: Option<(ActorId, ActorReference, M)>,
}

enum Event<M, R> {
    Exit(ActorId, R),
    Stop(Stop<M, R>),
}

impl<M, R> Signals<M, R> {
    // During a failed child restart, leave peer exits in the mailbox.
    // Only a parent exit or termination request interrupts recovery.
    fn event(&self, message: &M, only_parent: Option<ActorId>) -> Option<Event<M, R>> {
        if let Some((pid, reason)) = (self.take_exit)(message) {
            return only_parent.is_none_or(|parent| parent == pid).then_some(Event::Exit(pid, reason));
        }
        (self.take_stop)(message).map(Event::Stop)
    }
}


type Initialization<'a, M, R, D> = Pin<Box<dyn Future<Output = Result<Option<(Vec<ChildSpec<M, R, D>>, Options)>, R>> + Send + 'a>>;
type Starting<'a, T, E> = Pin<Box<dyn Future<Output = Result<T, E>> + Send + 'a>>;
type Factory<M, R, D, T, E> =
    Box<dyn for<'a> Fn(&'a Actor<M, R, D>) -> Starting<'a, T, E> + Send + Sync>;

pub struct ChildSpec<M, R: ExitReason, D, E = R, T = Option<ActorId>> {
    pub id: &'static str,
    pub restart: Restart,
    pub shutdown: Shutdown,
    pub start: Factory<M, R, D, T, E>,
}

pub enum StartFailure<R> {
    Ignore,
    Init(R),
    Timeout,
    Child { id: &'static str, reason: R },
    AlreadyStarted(Option<ActorId>),
}

struct Child<M, R: ExitReason, D> {
    spec: ChildSpec<M, R, D>,
    pid: Option<ActorId>,
}

struct RestartWindow {
    attempts: VecDeque<u64>,
    maximum: usize,
    seconds: u64,
}

impl RestartWindow {
    fn admit(&mut self, now: u64) -> bool {
        let oldest = now.saturating_sub(self.seconds);
        while self.attempts.front().is_some_and(|&time| time < oldest) {
            self.attempts.pop_front();
        }
        if self.attempts.len() >= self.maximum {
            return false;
        }
        self.attempts.push_back(now);
        true
    }
}

pub async fn start_link<M, R, D>(
    parent: &Actor<M, R, D>,
    name: Option<&'static str>,
    initialize: impl for<'a> FnOnce(&'a Actor<M, R, D>) -> Initialization<'a, M, R, D> + Send + 'static,
    timeout: fn() -> R,
    signals: Signals<M, R>,
) -> io::Result<Result<ActorId, StartFailure<R>>>
where
    M: Clone + Send + 'static,
    R: ExitReason,
    D: Default + Send + Sync + 'static,
{
    if name == Some("undefined") {
        return Ok(Err(StartFailure::AlreadyStarted(None)));
    }
    let parent_id = parent.pid();
    let (report, started) = oneshot::channel();
    let exit = signals.exit;
    let (pid, completed) = parent.spawn_confirmed(
        move |supervisor| {
            run(
                supervisor,
                parent_id,
                name,
                initialize,
                timeout,
                signals,
                report,
            )
        },
        Some(exit),
    )?;
    let startup = started.await;
    if matches!(startup, Ok(Ok(()))) {
        return Ok(Ok(pid));
    }
    // A failed startup can still own the registration until it completes.
    completed.await.map_err(io::Error::other)?;
    match startup {
        Ok(Err(failure)) => Ok(Err(failure)),
        Ok(Ok(())) => unreachable!("successful startup already returned"),
        Err(_) => Err(io::Error::other(
            "supervisor exited before startup acknowledgment",
        )),
    }
}

async fn run<M, R, D>(
    actor: Actor<M, R, D>,
    parent: ActorId,
    name: Option<&'static str>,
    initialize: impl for<'a> FnOnce(&'a Actor<M, R, D>) -> Initialization<'a, M, R, D> + Send + 'static,
    timeout: fn() -> R,
    signals: Signals<M, R>,
    report: oneshot::Sender<Result<(), StartFailure<R>>>,
) where
    M: Clone + Send + 'static,
    R: ExitReason,
    D: Default + Send + Sync + 'static,
{
    actor.set_trap_exit(true);
    if let Some(name) = name
        && let Err(error) = actor.register_server(name)
    {
        actor.unlink(parent);
        if let RegisterError::Taken(owner) = error {
            let _ = report.send(Err(StartFailure::AlreadyStarted(Some(owner))));
        }
        return;
    }
    // Initialization runs exactly once after registration. A failed name
    // claim cannot execute a user callback or create child processes.
    let (specifications, options) = match initialize(&actor).await {
        Ok(Some(plan)) => plan,
        Ok(None) => {
            actor.unlink(parent);
            let _ = report.send(Err(StartFailure::Ignore));
            return;
        }
        Err(reason) => {
            actor.unlink(parent);
            actor.mark_exit(reason.clone());
            let _ = report.send(Err(StartFailure::Init(reason)));
            return;
        }
    };
    let mut children: Vec<_> = specifications
        .into_iter()
        .map(|spec| Some(Child { spec, pid: None }))
        .collect();
    let group = 0..children.len();
    if let Err((index, reason)) = start_range(&actor, &mut children, group.clone()).await {
        let id = children[index]
            .as_ref()
            .expect("failed child has a specification")
            .spec
            .id;
        let stopped = stop_range(&actor, &mut children, group, &signals).await;
        actor.unlink(parent);
        if stopped.is_err() {
            actor.mark_exit(timeout());
            let _ = report.send(Err(StartFailure::Timeout));
            return;
        }
        actor.mark_exit(R::atom("shutdown"));
        let _ = report.send(Err(StartFailure::Child { id, reason }));
        return;
    }
    let _ = report.send(Ok(()));

    let mut window = RestartWindow {
        attempts: VecDeque::new(),
        maximum: options.max_restarts,
        seconds: options.max_seconds,
    };
    let origin = Instant::now();
    let acknowledge = |stop: Stop<M, R>| {
        if let Some((caller, reference, reply)) = stop.reply {
            actor.post_call_reply(caller, reference, reply);
        }
        stop.reason
    };
    let reason = 'supervised: loop {
        let event = actor
            .receive(Deadline::Infinite, |message| signals.event(message, None))
            .await
            .expect("an infinite receive waits for a signal");
        let (pid, reason) = match event {
            Event::Exit(pid, reason) => (pid, reason),
            Event::Stop(stop) => break acknowledge(stop),
        };
        if pid == parent {
            break reason;
        }
        let Some(index) = children
            .iter()
            .position(|child| child.as_ref().is_some_and(|child| child.pid == Some(pid)))
        else {
            continue;
        };
        let child = children[index]
            .as_mut()
            .expect("active child has a specification");
        child.pid = None;
        match child.spec.restart {
            Restart::Temporary => {
                children[index] = None;
                continue;
            }
            Restart::Transient if (signals.is_shutdown)(&reason) => continue,
            Restart::Permanent | Restart::Transient => {}
        }
        let mut failed = index;
        loop {
            if !window.admit(origin.elapsed().as_secs()) {
                break 'supervised R::atom("shutdown");
            }
            let affected = match options.strategy {
                Strategy::OneForOne => failed..failed + 1,
                Strategy::OneForAll => group.clone(),
                Strategy::RestForOne => failed..group.end,
            };
            if stop_range(&actor, &mut children, affected.clone(), &signals).await.is_err() {
                actor.mark_exit(timeout());
                return;
            }
            match start_range(&actor, &mut children, affected).await {
                Ok(()) => break,
                Err((index, _)) => {
                    failed = index;
                    tokio::task::yield_now().await;
                    if let Some(event) = actor
                        .receive(Deadline::Immediate, |message| {
                            signals.event(message, Some(parent))
                        })
                        .await
                    {
                        break 'supervised match event {
                            Event::Exit(_, reason) => reason,
                            Event::Stop(stop) => acknowledge(stop),
                        };
                    }
                }
            }
        }
    };
    let reason = match stop_range(&actor, &mut children, group, &signals).await {
        Ok(()) => reason,
        Err(InvalidWait) => timeout(),
    };
    actor.mark_exit(reason);
}

#[cfg(test)]
mod tests {
    use super::{RestartWindow, Shutdown, VecDeque};

    #[test]
    fn child_shutdown_after_removing_type_or_timeout() {
        use Shutdown::{BrutalKill, Graceful};
        let explicit = Some(Graceful(Some(17)));
        for (present, timeout, expected) in [
            (true, explicit, Some(17)),
            (false, explicit, Some(17)),
            (true, None, None),
            (false, None, Some(5000)),
            (false, Some(Graceful(None)), None),
            (true, Some(Graceful(Some(0))), Some(0)),
        ] {
            let Graceful(actual) = Shutdown::for_child(timeout, present) else {
                panic!("unexpected brutal kill")
            };
            assert_eq!(actual, expected);
        }
        for supervisor in [true, false] {
            assert!(matches!(
                Shutdown::for_child(Some(BrutalKill), supervisor),
                BrutalKill
            ));
        }
    }

    #[test]
    fn restart_attempts_on_the_oldest_second_still_count() {
        let mut window = RestartWindow {
            attempts: VecDeque::new(),
            maximum: 2,
            seconds: 5,
        };
        assert!(window.admit(0));
        assert!(window.admit(5));
        assert!(!window.admit(5));
        assert!(window.admit(6));
        assert!(!window.admit(10));
        assert!(window.admit(11));
    }
}

async fn start_range<M, R, D>(
    actor: &Actor<M, R, D>,
    children: &mut [Option<Child<M, R, D>>],
    range: Range<usize>,
) -> Result<(), (usize, R)>
where
    M: Clone + Send + 'static,
    R: ExitReason,
{
    for index in range {
        if let Some(child) = &mut children[index] {
            let pid = (child.spec.start)(actor)
                .await
                .map_err(|reason| (index, reason))?;
            if pid.is_none() && matches!(child.spec.restart, Restart::Temporary) {
                children[index] = None;
            } else {
                child.pid = pid;
            }
        }
    }
    Ok(())
}

#[derive(Debug)]
struct InvalidWait;

async fn stop_range<M, R, D>(
    actor: &Actor<M, R, D>,
    children: &mut [Option<Child<M, R, D>>],
    range: Range<usize>,
    signals: &Signals<M, R>,
) -> Result<(), InvalidWait> where
    M: Clone + Send + 'static,
    R: ExitReason,
    D: Default + Send + Sync + 'static,
{
    for index in range.rev() {
        let Some(child) = &mut children[index] else {
            continue;
        };
        if let Some(pid) = child.pid.take() {
            stop_checked(actor, pid, child.spec.shutdown, signals).await?;
        }
        if matches!(child.spec.restart, Restart::Temporary) {
            children[index] = None;
        }
    }
    Ok(())
}

pub(super) async fn stop_child<M, R, D>(
    actor: &Actor<M, R, D>,
    pid: ActorId,
    shutdown: Shutdown,
    signals: &Signals<M, R>,
) where
    M: Clone + Send + 'static,
    R: ExitReason,
    D: Default + Send + Sync + 'static,
{
    // Application.start uses Graceful(None) for its root (analysis/application/startup.rs).
    stop_checked(actor, pid, shutdown, signals).await.expect("checked application root wait");
}

async fn stop_checked<M, R, D>(
    actor: &Actor<M, R, D>, pid: ActorId, shutdown: Shutdown, signals: &Signals<M, R>,
) -> Result<(), InvalidWait> where
    M: Clone + Send + 'static, R: ExitReason, D: Default + Send + Sync + 'static,
{
    let Ok(reference) = actor.monitor(pid, signals.down) else {
        return Ok(());
    };
    let matches = |message: &M| (signals.matches_down)(message, reference).then_some(());
    if let Shutdown::Graceful(milliseconds) = shutdown {
        actor
            .exit_signal(pid, R::atom("shutdown"), signals.exit)
            .await;
        // OTP validates the receive timeout after monitor and exit,
        // even if DOWN has already arrived.
        if milliseconds.is_some_and(|ms| ms > u64::from(u32::MAX)) {
            return Err(InvalidWait);
        }
        if actor
            .receive(Deadline::after(milliseconds), matches)
            .await
            .is_some()
        {
            actor.unlink(pid);
            return Ok(());
        }
    }
    actor.exit_signal(pid, R::atom("kill"), signals.exit).await;
    actor.receive(Deadline::Infinite, matches).await;
    actor.unlink(pid);
    Ok(())
}
