// Starts the .app specifications ordered by the compiler. An application
// master owns the callback's root and handles explicit rollback.

#[cfg(feature = "application-environment-controller")]
use super::application_controller::Controller;
use super::supervisor::{self, ChildSpec, Shutdown, Signals};
use super::{Actor, ActorId, ApplicationMode, Deadline, ExitReason};
use std::collections::BTreeMap;
use std::future::{Future, poll_fn};
use std::io;
use std::pin::pin;
use std::sync::{Mutex, MutexGuard};
use std::task::Poll;
use tokio::sync::{Mutex as AsyncMutex, oneshot};

pub struct Applications {
    starting: AsyncMutex<()>,
    running: Mutex<BTreeMap<&'static str, Option<RunningTree>>>,
}

struct RunningTree {
    root: ActorId,
    rollback: oneshot::Sender<()>,
    stopped: oneshot::Receiver<()>,
}

enum StartReadiness {
    Running,
    Pending(Option<RunningTree>),
}

pub struct Spec<M, R: ExitReason, D> {
    pub app: &'static str,
    pub load_before: &'static [&'static str],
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
            starting: AsyncMutex::const_new(()),
            running: Mutex::new(BTreeMap::new()),
        }
    }

    fn running(&self) -> MutexGuard<'_, BTreeMap<&'static str, Option<RunningTree>>> {
        self.running
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn with_stopped<T>(
        &self,
        app: &str,
        alive: impl FnOnce(ActorId) -> bool,
        action: impl FnOnce() -> T,
    ) -> Option<T> {
        let running = self.running();
        if running
            .get(app)
            .is_some_and(|tree| tree.as_ref().is_none_or(|tree| alive(tree.root)))
        {
            return None;
        }
        let result = action();
        drop(running);
        Some(result)
    }

    fn prepare_start(
        &self,
        app: &'static str,
        load_before: &[&str],
        alive: impl Fn(ActorId) -> bool,
        prepare: fn(&str) -> io::Result<()>,
    ) -> io::Result<StartReadiness> {
        let mut running = self.running();
        let already_running = |name: &str| {
            running
                .get(name)
                .is_some_and(|tree| tree.as_ref().is_none_or(|tree| alive(tree.root)))
        };
        for &name in load_before {
            if !already_running(name) {
                prepare(name)?;
            }
        }
        if already_running(app) {
            Ok(StartReadiness::Running)
        } else {
            Ok(StartReadiness::Pending(running.remove(app).flatten()))
        }
    }

    pub async fn ensure_started<M, R, D>(
        &'static self,
        actor: &Actor<M, R, D>,
        specifications: Vec<Spec<M, R, D>>,
        mode: ApplicationMode,
        signals: Signals<M, R>,
        prepare: fn(&str) -> io::Result<()>,
        #[cfg(feature = "application-environment-controller")] controller: &'static Controller,
    ) -> io::Result<Result<Vec<&'static str>, StartFailure<R>>>
    where
        M: Clone + Send + 'static,
        R: ExitReason,
        D: Default + Send + Sync + 'static,
    {
        let (reported, outcome) = oneshot::channel();
        actor.spawn(move |coordinator| async move {
            let result = self
                .start_transaction(
                    &coordinator,
                    specifications,
                    mode,
                    signals,
                    prepare,
                    #[cfg(feature = "application-environment-controller")]
                    controller,
                )
                .await;
            let _ = reported.send(result);
        })?;
        outcome.await.map_err(io::Error::other)?
    }

    async fn start_transaction<M, R, D>(
        &'static self,
        actor: &Actor<M, R, D>,
        specifications: Vec<Spec<M, R, D>>,
        mode: ApplicationMode,
        signals: Signals<M, R>,
        prepare: fn(&str) -> io::Result<()>,
        #[cfg(feature = "application-environment-controller")] controller: &'static Controller,
    ) -> io::Result<Result<Vec<&'static str>, StartFailure<R>>>
    where
        M: Clone + Send + 'static,
        R: ExitReason,
        D: Default + Send + Sync + 'static,
    {
        // Serialize startup requests while leaving status queries available
        // to application callbacks and other actors.
        let _starting = self.starting.lock().await;
        let mut started = Vec::new();
        for specification in specifications {
            let app = specification.app;
            let load_before = specification.load_before;
            #[cfg(feature = "application-environment-controller")]
            let previous = {
                let alive = actor.process_liveness();
                controller
                    .wait(move || self.prepare_start(app, load_before, alive, prepare))
                    .await?
            };
            #[cfg(not(feature = "application-environment-controller"))]
            let previous = self.prepare_start(app, load_before, |pid| actor.is_alive(pid), prepare);
            let next = match previous {
                Ok(StartReadiness::Running) => continue,
                Ok(StartReadiness::Pending(previous)) => {
                    if let Some(tree) = previous {
                        tree.stop(actor, app).await;
                    }
                    match specification.tree {
                        Some(tree) => start_tree(actor, app, tree, mode, signals.clone())
                            .await
                            .map(|result| result.map(Some)),
                        None => Ok(Ok(None)),
                    }
                }
                Err(error) => Err(error),
            };
            let tree = match next {
                Ok(Ok(tree)) => tree,
                failed => {
                    for app in started.into_iter().rev() {
                        #[cfg(feature = "application-environment-controller")]
                        let previous = controller.wait(move || self.running().remove(app)).await?;
                        #[cfg(not(feature = "application-environment-controller"))]
                        let previous = self.running().remove(app);
                        if let Some(Some(tree)) = previous {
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
            };
            #[cfg(feature = "application-environment-controller")]
            controller
                .wait(move || self.running().insert(app, tree))
                .await?;
            #[cfg(not(feature = "application-environment-controller"))]
            self.running().insert(app, tree);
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
