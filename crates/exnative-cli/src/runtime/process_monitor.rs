use std::sync::atomic::AtomicBool;

#[derive(Clone, Copy)]
pub enum MonitorAliasMode {
    Explicit,
    Demonitor,
    ReplyDemonitor,
}

#[allow(dead_code, reason = "each program monitors in only some ways")]
pub enum MonitorDestination {
    Process(ActorId),
    Registered(&'static str),
}

pub struct SpawnMonitor<F> {
    pub alias: Option<MonitorAliasMode>,
    pub priority: bool,
    pub notify: F,
}

struct ConfiguredMonitor<M, R> {
    notify: Box<dyn FnOnce(ActorReference, Option<ActorId>, R) -> M + Send>,
    delivery: MonitorDelivery,
}

impl<M, R> ConfiguredMonitor<M, R> {
    fn post_configured(self, endpoint: &Pid<M>, reference: ActorReference, pid: Option<ActorId>, reason: R) {
        let value = (self.notify)(reference, pid, reason);
        endpoint.enqueue(|accepted| Message {
            accepted,
            value,
            alias: None,
            priority: self.delivery.priority,
            monitor: Some(self.delivery),
        });
    }
}

struct MonitorDelivery {
    id: NonZeroU64,
    active: Arc<AtomicBool>,
    revoke_alias: bool,
    priority: bool,
}

impl MonitorDelivery {
    fn admit(self, aliases: &mut AliasRegistry<impl Sized>) -> bool {
        if !self.active.swap(false, Ordering::Relaxed) {
            return false;
        }
        if self.revoke_alias {
            aliases.remove_reference(self.id);
        }
        true
    }

    fn cancel(self, aliases: &mut AliasRegistry<impl Sized>) {
        self.active.store(false, Ordering::Relaxed);
        if self.revoke_alias {
            aliases.remove_reference(self.id);
        }
    }
}

impl<M, R: ExitReason, D: Default> Actor<M, R, D> {
    pub fn monitor_configured(
        &self,
        destination: MonitorDestination,
        alias: Option<MonitorAliasMode>,
        priority: bool,
        notify: impl FnOnce(ActorReference, Option<ActorId>, R) -> M + Send + 'static,
    ) -> io::Result<ActorReference> {
        let reference = self.make_ref()?;
        let mut tasks = self.system.tasks.lock().unwrap();
        let (subject, kind) = match destination {
            MonitorDestination::Process(pid) => (Some(pid), MonitorKind::Process),
            MonitorDestination::Registered(name) => {
                (tasks.names.get(name).copied(), MonitorKind::Registered(name))
            }
        };
        // Resolve registered names under the same lock. In particular, a
        // self monitor must never publish an alias, even momentarily.
        if subject == Some(self.pid()) {
            return Ok(reference);
        }
        let configured = self.configure_monitor(reference, alias, priority, notify);
        if let Some(pid) = subject
            && pid.runtime == self.system.identity
            && tasks.endpoints.contains_key(&pid.process)
        {
            tasks.add_monitor(Monitor {
                reference,
                observer: self.pid(),
                subject: pid,
                notification: MonitorNotification::Configured(configured),
                kind,
            });
        } else {
            configured.post_configured(&self.endpoint, reference, subject, R::atom("noproc"));
        }
        Ok(reference)
    }

    fn configure_monitor(
        &self,
        reference: ActorReference,
        alias: Option<MonitorAliasMode>,
        priority: bool,
        notify: impl FnOnce(ActorReference, Option<ActorId>, R) -> M + Send + 'static,
    ) -> ConfiguredMonitor<M, R> {
        let id = NonZeroU64::new(reference.value).expect("actor references are nonzero");
        let monitor_active = Arc::new(AtomicBool::new(true));
        if let Some(mode) = alias {
            let reply = matches!(mode, MonitorAliasMode::ReplyDemonitor);
            self.system.aliases.lock().unwrap().insert(
                id,
                self.endpoint.clone(),
                if reply {
                    AliasMode::Reply
                } else {
                    AliasMode::Explicit
                },
                false,
                reply.then(|| monitor_active.clone()),
            );
        }
        ConfiguredMonitor {
            notify: Box::new(notify),
            delivery: MonitorDelivery {
                id,
                active: monitor_active,
                revoke_alias: matches!(
                    alias,
                    Some(MonitorAliasMode::Demonitor | MonitorAliasMode::ReplyDemonitor)
                ),
                priority,
            },
        }
    }

    fn retire_reply_monitors(&self, references: Vec<NonZeroU64>) {
        if !references.is_empty() {
            let mut tasks = self.system.tasks.lock().unwrap();
            for reference in references {
                tasks.remove_monitor(reference.get());
            }
        }
    }
}

impl<M: Send + 'static, R: ExitReason, D: Default + Send + Sync + 'static> Actor<M, R, D> {
    pub fn spawn_configured<F, T, N>(
        &self,
        #[cfg(feature = "actor-location")] initial: Option<Location>,
        entry: impl FnOnce(Actor<M, R, D>) -> F + Send + 'static,
        link: Option<ExitMessage<M, R>>,
        monitor: Option<SpawnMonitor<N>>,
    ) -> io::Result<(ActorId, Option<ActorReference>)>
    where
        F: Future<Output = T> + Send,
        N: FnOnce(ActorReference, Option<ActorId>, R) -> M + Send + 'static,
    {
        let mut alias = None;
        let (reference, monitor) = if let Some(monitor) = monitor {
            let reference = self.make_ref()?;
            alias = monitor.alias.map(|_| reference);
            let configured =
                self.configure_monitor(reference, monitor.alias, monitor.priority, monitor.notify);
            (
                Some(reference),
                Some((reference, MonitorNotification::Configured(configured))),
            )
        } else {
            (None, None)
        };
        let result = self.spawn_task(#[cfg(feature = "actor-location")] initial, entry, SpawnMode::Configured { link, monitor }, None);
        if result.is_err()
            && let Some(alias) = alias
        {
            self.unalias(alias);
        }
        result.map(|pid| (pid, reference))
    }
}
