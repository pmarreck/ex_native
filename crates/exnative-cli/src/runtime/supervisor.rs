use super::{Actor, ActorId, ActorReference, Deadline, ExitReason};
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

pub struct Options {
    pub strategy: Strategy,
    pub max_restarts: usize,
    pub max_seconds: u64,
}

#[derive(Clone)]
pub struct Signals<M, R> {
    pub exit: fn(ActorId, R) -> M,
    pub down: fn(ActorReference, ActorId, R) -> M,
    pub take_exit: fn(&M) -> Option<(ActorId, R)>,
    pub matches_down: fn(&M, ActorReference) -> bool,
    pub is_shutdown: fn(&R) -> bool,
}

type Starting<'a, R> = Pin<Box<dyn Future<Output = Result<Option<ActorId>, R>> + Send + 'a>>;
type Factory<M, R, D, E> = Box<dyn for<'a> Fn(&'a Actor<M, R, D>) -> Starting<'a, E> + Send + Sync>;

pub struct ChildSpec<M, R: ExitReason, D, E = R> {
    pub id: &'static str,
    pub restart: Restart,
    pub shutdown: Shutdown,
    pub start: Factory<M, R, D, E>,
}

pub struct StartFailure<R> {
    pub id: &'static str,
    pub reason: R,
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
    specifications: Vec<ChildSpec<M, R, D>>,
    options: Options,
    signals: Signals<M, R>,
) -> io::Result<Result<ActorId, StartFailure<R>>>
where
    M: Clone + Send + 'static,
    R: ExitReason,
    D: Default + Send + Sync + 'static,
{
    let parent_id = parent.pid();
    let (report, started) = oneshot::channel();
    let exit = signals.exit;
    let pid = parent.spawn_link(
        move |supervisor| {
            run(
                supervisor,
                parent_id,
                specifications,
                options,
                signals,
                report,
            )
        },
        exit,
    )?;
    match started.await {
        Ok(result) => Ok(result.map(|()| pid)),
        Err(_) => Err(io::Error::other(
            "supervisor exited before startup acknowledgment",
        )),
    }
}

async fn run<M, R, D>(
    actor: Actor<M, R, D>,
    parent: ActorId,
    specifications: Vec<ChildSpec<M, R, D>>,
    options: Options,
    signals: Signals<M, R>,
    report: oneshot::Sender<Result<(), StartFailure<R>>>,
) where
    M: Clone + Send + 'static,
    R: ExitReason,
    D: Default + Send + Sync + 'static,
{
    actor.trap_exit(true);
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
        stop_range(&actor, &mut children, group, &signals).await;
        actor.unlink(parent);
        actor.mark_exit(R::atom("shutdown"));
        let _ = report.send(Err(StartFailure { id, reason }));
        return;
    }
    let _ = report.send(Ok(()));

    let mut window = RestartWindow {
        attempts: VecDeque::new(),
        maximum: options.max_restarts,
        seconds: options.max_seconds,
    };
    let origin = Instant::now();
    let reason = 'supervised: loop {
        let (pid, reason) = actor
            .receive(Deadline::Infinite, signals.take_exit)
            .await
            .expect("an infinite receive waits for a signal");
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
            stop_range(&actor, &mut children, affected.clone(), &signals).await;
            match start_range(&actor, &mut children, affected).await {
                Ok(()) => break,
                Err((index, _)) => {
                    failed = index;
                    tokio::task::yield_now().await;
                    if let Some((_, reason)) = actor
                        .receive(Deadline::Immediate, |message| {
                            (signals.take_exit)(message).filter(|(sender, _)| *sender == parent)
                        })
                        .await
                    {
                        break 'supervised reason;
                    }
                }
            }
        }
    };
    stop_range(&actor, &mut children, group, &signals).await;
    actor.mark_exit(reason);
}

#[cfg(test)]
mod tests {
    use super::{RestartWindow, VecDeque};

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

async fn stop_range<M, R, D>(
    actor: &Actor<M, R, D>,
    children: &mut [Option<Child<M, R, D>>],
    range: Range<usize>,
    signals: &Signals<M, R>,
) where
    M: Clone + Send + 'static,
    R: ExitReason,
    D: Default + Send + Sync + 'static,
{
    for index in range.rev() {
        let Some(child) = &mut children[index] else {
            continue;
        };
        if let Some(pid) = child.pid.take() {
            stop_child(actor, pid, child.spec.shutdown, signals).await;
        }
        if matches!(child.spec.restart, Restart::Temporary) {
            children[index] = None;
        }
    }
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
    let Ok(reference) = actor.monitor(pid, signals.down) else {
        return;
    };
    let matches = |message: &M| (signals.matches_down)(message, reference).then_some(());
    if let Shutdown::Graceful(milliseconds) = shutdown {
        actor
            .exit_signal(pid, R::atom("shutdown"), signals.exit)
            .await;
        if actor
            .receive(Deadline::after(milliseconds), matches)
            .await
            .is_some()
        {
            actor.unlink(pid);
            return;
        }
    }
    actor.exit_signal(pid, R::atom("kill"), signals.exit).await;
    actor.receive(Deadline::Infinite, matches).await;
    actor.unlink(pid);
}
