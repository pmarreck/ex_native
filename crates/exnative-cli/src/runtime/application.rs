// Starts the application specifications that the compiler ordered from their
// .app files. Each callback-owned supervision tree has an independent owner.

use super::supervisor::{self, ChildSpec, Options, Shutdown, Signals, Strategy};
use super::{Actor, ActorId, ExitReason};
use std::collections::BTreeMap;
use std::io;
use tokio::sync::{Mutex, oneshot};

pub struct Applications {
    running: Mutex<BTreeMap<&'static str, Option<ActorId>>>,
}

pub struct Spec<M, R: ExitReason, D> {
    pub app: &'static str,
    pub tree: Option<ChildSpec<M, R, D>>,
}

pub struct StartFailure<R> {
    pub app: &'static str,
    pub reason: R,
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
        signals: Signals<M, R>,
    ) -> io::Result<Result<Vec<&'static str>, StartFailure<R>>>
    where
        M: Clone + Send + 'static,
        R: ExitReason,
        D: Default + Send + Sync + 'static,
    {
        let (reported, outcome) = oneshot::channel();
        actor.spawn(move |coordinator| async move {
            let result = self.start_transaction(&coordinator, specifications, signals).await;
            let _ = reported.send(result);
        })?;
        outcome.await.map_err(io::Error::other)?
    }

    async fn start_transaction<M, R, D>(
        &self,
        actor: &Actor<M, R, D>,
        specifications: Vec<Spec<M, R, D>>,
        signals: Signals<M, R>,
    ) -> io::Result<Result<Vec<&'static str>, StartFailure<R>>>
    where
        M: Clone + Send + 'static,
        R: ExitReason,
        D: Default + Send + Sync + 'static,
    {
        // The transaction includes callbacks and rollback. Other callers see
        // either the full start or the prior state. Its coordinator outlives
        // a caller that exits while waiting for the result.
        let mut running = self.running.lock().await;
        let mut started = Vec::new();
        for specification in specifications {
            let app = specification.app;
            if running.get(app).is_some_and(|owner| owner.is_none_or(|pid| actor.is_alive(pid))) {
                continue;
            }
            running.remove(app);
            let owner = if let Some(tree) = specification.tree {
                let options = Options { strategy: Strategy::OneForOne, max_restarts: 0, max_seconds: 1 };
                match supervisor::start_link(actor, vec![tree], options, signals.clone()).await {
                    Ok(Ok(owner)) => {
                        actor.unlink(owner);
                        Some(owner)
                    }
                    failed => {
                        for app in started.into_iter().rev() {
                            if let Some(Some(owner)) = running.remove(app) {
                                supervisor::stop_child(actor, owner, Shutdown::Graceful(None), &signals).await;
                            }
                        }
                        return match failed {
                            Ok(Err(failure)) => Ok(Err(StartFailure { app, reason: failure.reason })),
                            Err(error) => Err(error),
                            Ok(Ok(_)) => unreachable!("successful startup handled above"),
                        };
                    }
                }
            } else {
                None
            };
            running.insert(app, owner);
            started.push(app);
        }
        Ok(Ok(started))
    }
}
