use std::num::NonZeroU64;

#[derive(Clone, Copy)]
pub enum AliasMode {
    Explicit,
    Reply,
}

struct AliasRecord<M> {
    owner: Pid<M>,
    mode: AliasMode,
    priority: bool,
    reply_monitor: Option<Arc<AtomicBool>>,
}

struct AliasRegistry<M> {
    records: BTreeMap<NonZeroU64, AliasRecord<M>>,
    by_owner: BTreeMap<u64, BTreeSet<NonZeroU64>>,
    controller_monitors: BTreeMap<u64, BTreeSet<NonZeroU64>>,
}

impl<M> AliasRegistry<M> {
    fn new() -> Self {
        Self {
            records: BTreeMap::new(),
            by_owner: BTreeMap::new(),
            controller_monitors: BTreeMap::new(),
        }
    }

    fn insert(
        &mut self,
        id: NonZeroU64,
        owner: Pid<M>,
        mode: AliasMode,
        priority: bool,
        reply_monitor: Option<Arc<AtomicBool>>,
    ) {
        self.by_owner
            .entry(owner.id().process)
            .or_default()
            .insert(id);
        self.records.insert(
            id,
            AliasRecord {
                owner,
                mode,
                priority,
                reply_monitor,
            },
        );
    }

    fn destination(&self, id: NonZeroU64, priority: bool) -> Option<(Pid<M>, bool)> {
        self.records
            .get(&id)
            .map(|record| (record.owner.clone(), record.priority && priority))
    }

    fn admit(&mut self, id: NonZeroU64, retired: &mut Vec<NonZeroU64>) -> bool {
        let Some(record) = self.records.get(&id) else {
            return false;
        };
        if matches!(record.mode, AliasMode::Reply) {
            if let Some(active) = &record.reply_monitor {
                // Mark it before releasing the queue. A DOWN signal that
                // follows this reply must never become a mailbox message.
                active.store(false, Ordering::Relaxed);
                retired.push(id);
            }
            self.remove(id, record.owner.id().process);
        }
        true
    }

    fn revoke(&mut self, id: NonZeroU64, actor: ActorId) -> bool {
        if self
            .records
            .get(&id)
            .is_some_and(|record| record.owner.id() == actor)
        {
            self.remove(id, actor.process);
            true
        } else {
            false
        }
    }

    fn demonitor_controller(&mut self, id: NonZeroU64, actor: ActorId) -> bool {
        let Some(monitors) = self.controller_monitors.get_mut(&actor.process) else {
            return false;
        };
        if !monitors.remove(&id) {
            return false;
        }
        if monitors.is_empty() {
            self.controller_monitors.remove(&actor.process);
        }
        self.revoke(id, actor);
        true
    }

    fn remove(&mut self, id: NonZeroU64, owner: u64) {
        self.records.remove(&id);
        if let Some(ids) = self.by_owner.get_mut(&owner) {
            ids.remove(&id);
            if ids.is_empty() {
                self.by_owner.remove(&owner);
            }
        }
    }

    fn remove_reference(&mut self, id: NonZeroU64) {
        if let Some(record) = self.records.get(&id) {
            self.remove(id, record.owner.id().process);
        }
    }

    fn remove_owner(&mut self, owner: ActorId) {
        self.controller_monitors.remove(&owner.process);
        if let Some(ids) = self.by_owner.remove(&owner.process) {
            for id in ids {
                self.records.remove(&id);
            }
        }
    }
}

impl<M, R: ExitReason, D: Default> Actor<M, R, D> {
    pub fn alias(&self, mode: AliasMode, priority: bool) -> io::Result<ActorReference> {
        let reference = self.make_ref()?;
        let id = NonZeroU64::new(reference.value).expect("actor references are nonzero");
        self.system
            .aliases
            .lock()
            .unwrap()
            .insert(id, self.endpoint.clone(), mode, priority, None);
        Ok(reference)
    }

    pub fn unalias(&self, reference: ActorReference) -> bool {
        reference.runtime == self.system.identity
            && NonZeroU64::new(reference.value)
                .is_some_and(|id| self.system.aliases.lock().unwrap().revoke(id, self.pid()))
    }

    pub fn post_alias(&self, reference: ActorReference, value: M, priority: bool) {
        if reference.runtime != self.system.identity {
            return;
        }
        let Some(id) = NonZeroU64::new(reference.value) else {
            return;
        };
        post_alias(&self.system.aliases, id, value, priority);
    }

    pub fn controller_reply_alias(
        &self,
    ) -> io::Result<(ActorReference, impl FnOnce(M) + Send + 'static)>
    where
        M: Send + 'static,
    {
        let reference = self.make_ref()?;
        let id = NonZeroU64::new(reference.value).expect("actor references are nonzero");
        let aliases = self.system.aliases.clone();
        {
            let mut registry = aliases.lock().unwrap();
            registry.insert(id, self.endpoint.clone(), AliasMode::Explicit, false, None);
            // The controller monitor survives explicit revocation of its reply alias.
            registry
                .controller_monitors
                .entry(self.pid().process)
                .or_default()
                .insert(id);
        }
        Ok((reference, move |value| {
            post_alias(&aliases, id, value, false)
        }))
    }
}

fn post_alias<M>(aliases: &Mutex<AliasRegistry<M>>, id: NonZeroU64, value: M, priority: bool) {
    let destination = aliases.lock().unwrap().destination(id, priority);
    // Release the alias table before taking the destination mailbox lock.
    // An unalias may prevent delivery until the destination admits the signal.
    if let Some((destination, priority)) = destination {
        destination.enqueue(|accepted| Message {
            accepted,
            value,
            alias: Some(id),
            priority,
            monitor: None,
        });
    }
}

struct AliasMailbox<M> {
    pending: VecDeque<Message<M>>,
    ready: [VecDeque<Message<M>>; 2],
}

struct Admission<M> {
    rejected: Vec<Message<M>>,
    retired: Vec<NonZeroU64>,
}

impl<M> Default for AliasMailbox<M> {
    fn default() -> Self {
        Self {
            pending: VecDeque::new(),
            ready: [VecDeque::new(), VecDeque::new()],
        }
    }
}

impl<M> AliasMailbox<M> {
    fn push_back(&mut self, message: Message<M>) {
        self.pending.push_back(message);
    }

    fn admit(&mut self, aliases: &Mutex<AliasRegistry<M>>, deadline: Deadline) -> Admission<M> {
        let mut admission = Admission {
            rejected: Vec::new(),
            retired: Vec::new(),
        };
        if !self.pending.is_empty() {
            let mut aliases = aliases.lock().unwrap();
            while self
                .pending
                .front()
                .is_some_and(|message| eligible(message, deadline))
            {
                let mut message = self.pending.pop_front().expect("checked pending signal");
                let keep = if let Some(id) = message.alias.take() {
                    aliases.admit(id, &mut admission.retired)
                } else {
                    message
                        .monitor
                        .take()
                        .is_none_or(|monitor| monitor.admit(&mut aliases))
                };
                if keep {
                    let lane = if message.priority { 0 } else { 1 };
                    self.ready[lane].push_back(message);
                } else {
                    admission.rejected.push(message);
                }
            }
        }
        admission
    }
}

fn eligible<M>(message: &Message<M>, deadline: Deadline) -> bool {
    !matches!(deadline, Deadline::At(at) if message.accepted > at)
}

impl<M> Pid<M> {
    fn admit_pending(&self) -> Vec<NonZeroU64> {
        let Some(mailbox) = self.mailbox.upgrade() else {
            return Vec::new();
        };
        let admission = {
            let mut queue = mailbox.queue.lock().unwrap();
            queue
                .as_mut()
                .map(|queue| queue.admit(&mailbox.aliases, Deadline::Infinite))
        };
        admission.map_or_else(Vec::new, |admission| admission.retired)
    }

    fn remove_first(&self, mut predicate: impl FnMut(&M) -> bool) -> Vec<NonZeroU64> {
        if let Some(mailbox) = self.mailbox.upgrade() {
            let mut guard = mailbox.queue.lock().unwrap();
            let Some(queue) = guard.as_mut() else {
                return Vec::new();
            };
            let admission = queue.admit(&mailbox.aliases, Deadline::Infinite);
            let selected = queue.ready.iter_mut().find_map(|lane| {
                let index = lane.iter().position(|message| predicate(&message.value))?;
                lane.remove(index)
            });
            drop(guard);
            drop(selected);
            admission.retired
        } else {
            Vec::new()
        }
    }
}

impl<M: Clone> Inbox<M> {
    async fn receive_following_signals<T>(
        &mut self,
        deadline: Deadline,
        mut select: impl FnMut(&M) -> Option<T>,
        mut retire: impl FnMut(Vec<NonZeroU64>),
    ) -> Option<T> {
        let mut scanned = [0, 0];
        let mut refresh = true;
        loop {
            let (admission, candidate) = {
                let mut guard = self.mailbox.queue.lock().unwrap();
                let queue = guard.as_mut().unwrap();
                let admission = refresh.then(|| queue.admit(&self.mailbox.aliases, deadline));
                let candidate = queue.ready.iter().enumerate().find_map(|(lane, messages)| {
                    messages
                        .get(scanned[lane])
                        .filter(|message| eligible(message, deadline))
                        .map(|message| (lane, message.value.clone()))
                });
                (admission, candidate)
            };
            if let Some(admission) = admission {
                // Task removal can race with the subject posting DOWN.
                // Its pending signal consults the disarmed reference.
                // Never take the task lock while holding a mailbox lock.
                drop(admission.rejected);
                retire(admission.retired);
            }
            refresh = !matches!(deadline, Deadline::Immediate);

            if let Some((lane, candidate)) = candidate {
                if let Some(result) = select(&candidate) {
                    let removed = self.mailbox.queue.lock().unwrap().as_mut().unwrap().ready[lane]
                        .remove(scanned[lane]);
                    drop(removed);
                    return Some(result);
                }
                scanned[lane] += 1;
                continue;
            }

            match deadline {
                Deadline::Immediate => return None,
                Deadline::At(at) if Instant::now() >= at => return None,
                Deadline::At(at) => {
                    let _ = timeout_at(at, self.mailbox.ready.notified()).await;
                }
                Deadline::Infinite => self.mailbox.ready.notified().await,
            }
        }
    }
}
