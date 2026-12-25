// Starts the .app specifications ordered by the compiler. An application
// master owns the callback's root and handles explicit rollback.

#[cfg(feature = "application-environment-controller")]
use super::application_controller::Controller;
use super::supervisor::{self, ChildSpec, Shutdown, Signals};
use super::{Actor, ActorId, ApplicationMode, Deadline, ExitReason};
use std::collections::BTreeMap;
use std::future::{Future, poll_fn};
use std::io;
use std::pin::{Pin, pin};
use std::sync::{Mutex, MutexGuard};
use std::task::Poll;
use tokio::sync::{Mutex as AsyncMutex, oneshot};

pub struct Applications<R> {
    starting: AsyncMutex<()>,
    running: Mutex<BTreeMap<&'static str, Option<RunningTree<R>>>>,
}

struct RunningTree<R> {
    root: ActorId,
    rollback: oneshot::Sender<()>,
    stopped: oneshot::Receiver<R>,
}

enum StartReadiness<R> {
    Running,
    MissingDependency(&'static str),
    Pending(Option<RunningTree<R>>),
}

type Callback<M, R, D, T> = Box<
    dyn for<'a> FnOnce(&'a Actor<M, R, D>) -> Pin<Box<dyn Future<Output = T> + Send + 'a>> + Send,
>;
pub type Stop<M, R, D> = Callback<M, R, D, ()>;
pub type Prepare<M, R, D> = Callback<M, R, D, Option<Stop<M, R, D>>>;

pub struct Started<M, R: ExitReason, D> {
    pub root: ActorId,
    pub prepare: Option<Prepare<M, R, D>>,
}

type ApplicationTree<M, R, D> = ChildSpec<M, R, D, StartError<R>, Option<Started<M, R, D>>>;

pub struct Spec<M, R: ExitReason, D> {
    pub app: &'static str,
    pub load_before: &'static [&'static str],
    pub required_running: &'static [&'static str],
    pub tree: Option<ApplicationTree<M, R, D>>,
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

pub enum StartFailure<R> {
    Callback {
        app: &'static str,
        error: StartError<R>,
    },
    MissingDependency(&'static str),
}

impl<R: ExitReason> Applications<R> {
    pub const fn new() -> Self {
        Self {
            starting: AsyncMutex::const_new(()),
            running: Mutex::new(BTreeMap::new()),
        }
    }

    fn running(&self) -> MutexGuard<'_, BTreeMap<&'static str, Option<RunningTree<R>>>> {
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

    pub async fn stop<M, D>(
        &'static self,
        actor: &Actor<M, R, D>,
        app: &'static str,
        #[cfg(feature = "application-environment-controller")] controller: &'static Controller,
    ) -> io::Result<bool>
    where
        M: Clone + Send + 'static,
        D: Default + Send + Sync + 'static,
    {
        let (reported, outcome) = oneshot::channel();
        actor.spawn(#[cfg(feature = "actor-location")] None, move |coordinator| async move {
            let result = self
                .stop_transaction(
                    &coordinator,
                    app,
                    #[cfg(feature = "application-environment-controller")]
                    controller,
                )
                .await;
            let _ = reported.send(result);
        })?;
        outcome.await.map_err(io::Error::other)?
    }

    async fn stop_transaction<M, D: Default>(
        &'static self,
        actor: &Actor<M, R, D>,
        app: &'static str,
        #[cfg(feature = "application-environment-controller")] controller: &'static Controller,
    ) -> io::Result<bool> {
        let _starting = self.starting.lock().await;
        // Keep the application marked as running until the master has stopped
        // the tree, so concurrent resource unload cannot overtake shutdown.
        let acquire = move || self.running().get_mut(app).map(Option::take);
        #[cfg(feature = "application-environment-controller")]
        let previous = controller.wait(acquire).await?;
        #[cfg(not(feature = "application-environment-controller"))]
        let previous = acquire();
        let started = match previous {
            None => return Ok(false),
            Some(None) => true,
            Some(Some(tree)) => {
                let alive = actor.is_alive(tree.root);
                tree.stop(actor, app).await;
                alive
            }
        };
        #[cfg(feature = "application-environment-controller")]
        controller.wait(move || self.running().remove(app)).await?;
        #[cfg(not(feature = "application-environment-controller"))]
        self.running().remove(app);
        Ok(started)
    }

    fn prepare_start(
        &self,
        app: &'static str,
        load_before: &[&str],
        required_running: &[&'static str],
        alive: impl Fn(ActorId) -> bool,
        prepare: fn(&str) -> io::Result<()>,
    ) -> io::Result<StartReadiness<R>> {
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
        } else if let Some(dependency) = required_running.iter().find(|dep| !already_running(dep)) {
            Ok(StartReadiness::MissingDependency(dependency))
        } else {
            Ok(StartReadiness::Pending(running.remove(app).flatten()))
        }
    }

    pub async fn ensure_started<M, D>(
        &'static self,
        actor: &Actor<M, R, D>,
        specifications: Vec<Spec<M, R, D>>,
        mode: ApplicationMode,
        concurrent: bool,
        signals: Signals<M, R>,
        prepare: fn(&str) -> io::Result<()>,
        #[cfg(feature = "application-environment-controller")] controller: &'static Controller,
    ) -> io::Result<Result<Vec<&'static str>, StartFailure<R>>>
    where
        M: Clone + Send + 'static,
        D: Default + Send + Sync + 'static,
    {
        let (reported, outcome) = oneshot::channel();
        actor.spawn(#[cfg(feature = "actor-location")] None, move |coordinator| async move {
            let result = self
                .start_transaction(
                    &coordinator,
                    specifications,
                    mode,
                    concurrent,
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

    async fn start_transaction<M, D>(
        &'static self,
        actor: &Actor<M, R, D>,
        specifications: Vec<Spec<M, R, D>>,
        mode: ApplicationMode,
        concurrent: bool,
        signals: Signals<M, R>,
        prepare: fn(&str) -> io::Result<()>,
        #[cfg(feature = "application-environment-controller")] controller: &'static Controller,
    ) -> io::Result<Result<Vec<&'static str>, StartFailure<R>>>
    where
        M: Clone + Send + 'static,
        D: Default + Send + Sync + 'static,
    {
        // Allow status queries while guarding startup and rollback as one transaction.
        let _starting = self.starting.lock().await;
        if concurrent {
            return self
                .start_concurrent(
                    actor,
                    specifications,
                    mode,
                    signals,
                    prepare,
                    #[cfg(feature = "application-environment-controller")]
                    controller,
                )
                .await;
        }

        let mut started = Vec::new();
        for specification in specifications {
            let app = specification.app;
            let result = self
                .start_one(
                    actor,
                    specification,
                    mode,
                    signals.clone(),
                    prepare,
                    #[cfg(feature = "application-environment-controller")]
                    controller,
                )
                .await;
            let failure = match result {
                Ok(Ok(true)) => {
                    started.push(app);
                    continue;
                }
                Ok(Ok(false)) => continue,
                Ok(Err(failure)) => Ok(failure),
                Err(error) => Err(error),
            };
            return self
                .rollback_start(
                    actor,
                    mode,
                    started,
                    failure,
                    #[cfg(feature = "application-environment-controller")]
                    controller,
                )
                .await;
        }
        Ok(Ok(started))
    }

    async fn start_one<M, D>(
        &'static self,
        actor: &Actor<M, R, D>,
        specification: Spec<M, R, D>,
        mode: ApplicationMode,
        signals: Signals<M, R>,
        prepare: fn(&str) -> io::Result<()>,
        #[cfg(feature = "application-environment-controller")] controller: &'static Controller,
    ) -> io::Result<Result<bool, StartFailure<R>>>
    where
        M: Clone + Send + 'static,
        D: Default + Send + Sync + 'static,
    {
        let app = specification.app;
        let load_before = specification.load_before;
        let required_running = specification.required_running;
        #[cfg(feature = "application-environment-controller")]
        let readiness = {
            let alive = actor.process_liveness();
            controller
                .wait(move || {
                    self.prepare_start(app, load_before, required_running, alive, prepare)
                })
                .await??
        };
        #[cfg(not(feature = "application-environment-controller"))]
        let readiness = self.prepare_start(
            app,
            load_before,
            required_running,
            |pid| actor.is_alive(pid),
            prepare,
        )?;

        let previous = match readiness {
            StartReadiness::Running => return Ok(Ok(false)),
            StartReadiness::MissingDependency(dependency) => {
                return Ok(Err(StartFailure::MissingDependency(dependency)));
            }
            StartReadiness::Pending(previous) => previous,
        };
        if let Some(tree) = previous {
            tree.stop(actor, app).await;
        }
        let tree = match specification.tree {
            Some(tree) => match start_tree(actor, app, tree, mode, signals).await? {
                Ok(tree) => Some(tree),
                Err(error) => return Ok(Err(StartFailure::Callback { app, error })),
            },
            None => None,
        };
        #[cfg(feature = "application-environment-controller")]
        controller
            .wait(move || self.running().insert(app, tree))
            .await?;
        #[cfg(not(feature = "application-environment-controller"))]
        self.running().insert(app, tree);
        Ok(Ok(true))
    }

    async fn rollback_start<M, D: Default>(
        &'static self,
        actor: &Actor<M, R, D>,
        mode: ApplicationMode,
        started: Vec<&'static str>,
        failure: io::Result<StartFailure<R>>,
        #[cfg(feature = "application-environment-controller")] controller: &'static Controller,
    ) -> io::Result<Result<Vec<&'static str>, StartFailure<R>>> {
        for app in started.into_iter().rev() {
            #[cfg(feature = "application-environment-controller")]
            let running = controller.wait(move || self.running().remove(app)).await?;
            #[cfg(not(feature = "application-environment-controller"))]
            let running = self.running().remove(app);
            if let Some(Some(tree)) = running {
                tree.stop(actor, app).await;
            }
        }

        let failure = failure?;
        if let StartFailure::Callback { app, error } = &failure {
            let fatal = match mode {
                ApplicationMode::Temporary => false,
                ApplicationMode::Transient => {
                    !error.exited || error.reason.atom_name() != Some("normal")
                }
                ApplicationMode::Permanent => true,
            };
            if fatal {
                actor.report_application_failure("application_start_failure", app, error.reason.clone());
            }
        }
        Ok(Err(failure))
    }
}

impl<R: ExitReason> RunningTree<R> {
    async fn stop<M, D: Default>(self, actor: &Actor<M, R, D>, app: &'static str) {
        // Policy removal and target exit compete under the same registry lock.
        actor.untrack_application_root(self.root, app);
        let _ = self.rollback.send(());
        // Completion establishes that the callback process and its
        // registrations are gone before a stop or restart can return.
        let _ = self.stopped.await;
    }
}

async fn start_tree<M, R, D>(
    actor: &Actor<M, R, D>,
    app: &'static str,
    tree: ApplicationTree<M, R, D>,
    mode: ApplicationMode,
    signals: Signals<M, R>,
) -> io::Result<Result<RunningTree<R>, StartError<R>>>
where
    M: Clone + Send + 'static,
    R: ExitReason,
    D: Default + Send + Sync + 'static,
{
    let (ready, started) = oneshot::channel();
    let (rollback, stopping) = oneshot::channel();
    let (owner_finished, owner) = oneshot::channel::<(oneshot::Receiver<R>, bool)>();
    let (leader, stopped) = actor.spawn_confirmed(
        move |leader| async move {
            let established = match owner.await {
                Ok((finished, established)) => {
                    let _ = finished.await;
                    established
                }
                Err(_) => false,
            };
            if established {
                leader.stop_application_group().await;
            } else {
                // A refused startup leaves unlinked children alive in OTP.
                leader.discard_application_registration();
            }
        },
        None,
    )?;
    actor.register_application_group(leader, app)?;
    let (_, owner_stopped) = actor.spawn_confirmed(
        move |master| async move {
            if !master.set_group_leader(master.pid(), leader) {
                let _ = ready.send(Err(StartError::rejected(R::atom("noproc"))));
                return;
            }
            master.set_trap_exit(true);
            let Started { root, prepare } = match (tree.start)(&master).await {
                Ok(Some(started)) if started.root != master.pid() => started,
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
                    master.report_application_failure("application_terminated", app, early);
                }
                let _ = ready.send(Ok(root));
                if let Some(prepare) = prepare
                    && let Some(stop) = prepare(&master).await
                {
                    stop(&master).await;
                }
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
            let stop = match prepare {
                Some(prepare) => prepare(&master).await,
                None => None,
            };
            if rollback_requested {
                master.untrack_application_root(root, app);
                master.demonitor(watched);
                supervisor::stop_child(&master, root, tree.shutdown, &signals).await;
            }
            if let Some(stop) = stop {
                stop(&master).await;
            }
        },
        None,
    )?;
    let outcome = started.await;
    let _ = owner_finished.send((owner_stopped, matches!(outcome, Ok(Ok(_)))));
    let root = match outcome {
        Ok(Ok(root)) => root,
        Ok(Err(error)) => {
            let _ = stopped.await;
            return Ok(Err(error));
        }
        Err(error) => {
            let _ = stopped.await;
            return Err(io::Error::other(error));
        }
    };
    Ok(Ok(RunningTree {
        root,
        rollback,
        stopped,
    }))
}
