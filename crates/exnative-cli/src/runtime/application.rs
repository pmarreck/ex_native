// Starts the .app specifications ordered by the compiler. An application
// master owns the callback's root and handles explicit rollback.

use super::supervisor::{self, ChildSpec, Shutdown, Signals};
use super::{Actor, ActorId, ApplicationMode, Deadline, ExitReason};
use std::collections::BTreeMap;
use std::future::{Future, poll_fn};
use std::io;
use std::pin::pin;
use std::task::Poll;
use tokio::sync::{Mutex, oneshot};

pub struct Applications {
    running: Mutex<BTreeMap<&'static str, Option<RunningTree>>>,
}

struct RunningTree {
    root: ActorId,
    rollback: oneshot::Sender<()>,
    stopped: oneshot::Receiver<()>,
}

pub struct Spec<M, R: ExitReason, D> {
    pub app: &'static str,
    pub tree: Option<ChildSpec<M, R, D, StartError<R>>>,
}

pub struct StartError<R> {
    pub reason: R,
    pub exited: bool,
}

impl<R> StartError<R> {
    pub fn rejected(reason: R) -> Self {
        Self {
            reason,
            exited: false,
        }
    }
}

pub struct StartFailure<R> {
    pub app: &'static str,
    pub error: StartError<R>,
}

impl Applications {
    pub const fn new() -> Self {
        Self {
            running: Mutex::const_new(BTreeMap::new()),
        }
    }

    pub async fn ensure_started<M, R, D>(
        &'static self,
        actor: &Actor<M, R, D>,
        specifications: Vec<Spec<M, R, D>>,
        mode: ApplicationMode,
        signals: Signals<M, R>,
    ) -> io::Result<Result<Vec<&'static str>, StartFailure<R>>>
    where
        M: Clone + Send + 'static,
        R: ExitReason,
        D: Default + Send + Sync + 'static,
    {
        let (reported, outcome) = oneshot::channel();
        actor.spawn(move |coordinator| async move {
            let result = self
                .start_transaction(&coordinator, specifications, mode, signals)
                .await;
            let _ = reported.send(result);
        })?;
        outcome.await.map_err(io::Error::other)?
    }

    async fn start_transaction<M, R, D>(
        &self,
        actor: &Actor<M, R, D>,
        specifications: Vec<Spec<M, R, D>>,
        mode: ApplicationMode,
        signals: Signals<M, R>,
    ) -> io::Result<Result<Vec<&'static str>, StartFailure<R>>>
    where
        M: Clone + Send + 'static,
        R: ExitReason,
        D: Default + Send + Sync + 'static,
    {
        // Other callers see the finished transaction. The coordinator
        // outlives callers that exit while waiting for the result.
        let mut running = self.running.lock().await;
        let mut started = Vec::new();
        for specification in specifications {
            let app = specification.app;
            if running
                .get(app)
                .is_some_and(|tree| tree.as_ref().is_none_or(|tree| actor.is_alive(tree.root)))
            {
                continue;
            }
            if let Some(Some(tree)) = running.remove(app) {
                tree.stop(actor, app).await;
            }
            let tree = if let Some(tree) = specification.tree {
                match start_tree(actor, app, tree, mode, signals.clone()).await {
                    Ok(Ok(tree)) => Some(tree),
                    failed => {
                        for app in started.into_iter().rev() {
                            if let Some(Some(tree)) = running.remove(app) {
                                tree.stop(actor, app).await;
                            }
                        }
                        return match failed {
                            Ok(Err(error)) => {
                                let fatal = match mode {
                                    ApplicationMode::Temporary => false,
                                    ApplicationMode::Transient => {
                                        !error.exited || error.reason.atom_name() != Some("normal")
                                    }
                                    ApplicationMode::Permanent => true,
                                };
                                if fatal {
                                    actor.fail_application(
                                        "application_start_failure",
                                        app,
                                        error.reason.clone(),
                                    );
                                }
                                Ok(Err(StartFailure { app, error }))
                            }
                            Err(error) => Err(error),
                            Ok(Ok(_)) => unreachable!("successful startup handled above"),
                        };
                    }
                }
            } else {
                None
            };
            running.insert(app, tree);
            started.push(app);
        }
        Ok(Ok(started))
    }
}

impl RunningTree {
    async fn stop<M, R: ExitReason, D: Default>(self, actor: &Actor<M, R, D>, app: &'static str) {
        // Policy removal and target exit compete under the same registry lock.
        actor.untrack_application_root(self.root, app);
        let _ = self.rollback.send(());
        let _ = self.stopped.await;
    }
}

async fn start_tree<M, R, D>(
    actor: &Actor<M, R, D>,
    app: &'static str,
    tree: ChildSpec<M, R, D, StartError<R>>,
    mode: ApplicationMode,
    signals: Signals<M, R>,
) -> io::Result<Result<RunningTree, StartError<R>>>
where
    M: Clone + Send + 'static,
    R: ExitReason,
    D: Default + Send + Sync + 'static,
{
    let (ready, started) = oneshot::channel();
    let (rollback, stopping) = oneshot::channel();
    let (done, stopped) = oneshot::channel();
    actor.spawn(move |master| async move {
        master.trap_exit(true);
        let root = match (tree.start)(&master).await {
            Ok(Some(pid)) if pid != master.pid() => pid,
            result => {
                let _ = ready.send(Err(result
                    .err()
                    .unwrap_or_else(|| StartError::rejected(R::atom("bad_return_value")))));
                return;
            }
        };
        if !master.track_application_root(root, app, mode) {
            // A short-lived linked root can exit before start/2 returns.
            // Its link message preserves the reason after the PID is gone.
            let early = master
                .receive(Deadline::after(Some(0)), |message| {
                    let (sender, reason) = (signals.take_exit)(message)?;
                    (sender == root).then_some(reason)
                })
                .await
                .unwrap_or_else(|| R::atom("noproc"));
            if mode.stops_runtime(&early) {
                master.fail_application("application_terminated", app, early);
            }
            let _ = ready.send(Ok(root));
            return;
        }
        let watched = match master.monitor(root, signals.down) {
            Ok(reference) => reference,
            Err(_) => {
                master.untrack_application_root(root, app);
                supervisor::stop_child(&master, root, tree.shutdown, &signals).await;
                let _ = ready.send(Err(StartError::rejected(R::atom("system_limit"))));
                return;
            }
        };
        let _ = ready.send(Ok(root));
        let rollback_requested = {
            let mut stopping = pin!(stopping);
            let mut down = pin!(master.receive(Deadline::Infinite, |message| {
                (signals.matches_down)(message, watched).then_some(())
            }));
            poll_fn(|context| {
                if stopping.as_mut().poll(context).is_ready() {
                    Poll::Ready(true)
                } else {
                    down.as_mut().poll(context).map(|_| false)
                }
            })
            .await
        };
        if rollback_requested {
            master.untrack_application_root(root, app);
            master.demonitor(watched);
            supervisor::stop_child(&master, root, tree.shutdown, &signals).await;
        }
        let _ = done.send(());
    })?;
    let root = match started.await.map_err(io::Error::other)? {
        Ok(root) => root,
        Err(reason) => return Ok(Err(reason)),
    };
    Ok(Ok(RunningTree {
        root,
        rollback,
        stopped,
    }))
}
