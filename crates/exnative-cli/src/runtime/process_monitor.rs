use std::sync::atomic::AtomicBool;

#[derive(Clone, Copy)]
pub enum MonitorAliasMode {
    Explicit,
    Demonitor,
    ReplyDemonitor,
}

pub enum MonitorDestination {
    Process(ActorId),
    Registered(&'static str),
}

struct ConfiguredMonitor<M, R> {
    notify: Box<dyn FnOnce(ActorReference, Option<ActorId>, R) -> M + Send>,
    delivery: MonitorDelivery,
}

impl<M, R> ConfiguredMonitor<M, R> {
    fn post(self, endpoint: &Pid<M>, reference: ActorReference, pid: Option<ActorId>, reason: R) {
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
        let id = NonZeroU64::new(reference.value).expect("actor references are nonzero");
        let monitor_active = Arc::new(AtomicBool::new(true));
        let mut tasks = self.system.tasks.lock().unwrap();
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
        let configured = ConfiguredMonitor {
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
        };
        let subject = match destination {
            MonitorDestination::Process(pid) => Some(pid),
            MonitorDestination::Registered(name) => tasks.names.get(name).copied(),
        };
        if let Some(pid) = subject
            && pid.runtime == self.system.identity
            && tasks.endpoints.contains_key(&pid.process)
        {
            tasks.add_monitor(Monitor {
                reference,
                observer: self.pid(),
                subject: pid,
                notification: MonitorNotification::Configured(configured),
                kind: MonitorKind::Process,
            });
        } else {
            configured.post(&self.endpoint, reference, subject, R::atom("noproc"));
        }
        Ok(reference)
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
