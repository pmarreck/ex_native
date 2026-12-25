#[derive(Clone, Copy)]
pub enum TimerRecipient {
    Process(ActorId),
    Name(&'static str),
}

struct ActorTimers<M> {
    records: BTreeMap<u64, TimerRecord<M>>,
    by_process: BTreeMap<u64, BTreeSet<u64>>,
    requests: VecDeque<TimerRequest<M>>,
    servicing_requests: bool,
}

type TimerReply<M> = fn(ActorReference, Option<u64>) -> M;

struct TimerRequest<M> {
    caller: ActorId,
    reference: ActorReference,
    cancel: bool,
    reply: Option<TimerReply<M>>,
}

struct TimerRecord<M> {
    recipient: TimerRecipient,
    deadline: Instant,
    message: M,
    task: AbortHandle,
}

impl<M> ActorTimers<M> {
    fn new() -> Self {
        Self {
            records: BTreeMap::new(),
            by_process: BTreeMap::new(),
            requests: VecDeque::new(),
            servicing_requests: false,
        }
    }

    fn insert(&mut self, id: u64, timer: TimerRecord<M>) {
        if let TimerRecipient::Process(pid) = timer.recipient {
            self.by_process.entry(pid.process).or_default().insert(id);
        }
        self.records.insert(id, timer);
    }

    fn remove(&mut self, id: u64) -> Option<TimerRecord<M>> {
        let timer = self.records.remove(&id)?;
        if let TimerRecipient::Process(pid) = timer.recipient
            && let Some(ids) = self.by_process.get_mut(&pid.process)
        {
            ids.remove(&id);
            if ids.is_empty() {
                self.by_process.remove(&pid.process);
            }
        }
        Some(timer)
    }

    fn remove_process(&mut self, pid: ActorId) -> Vec<TimerRecord<M>> {
        let Some(ids) = self.by_process.remove(&pid.process) else {
            return Vec::new();
        };
        ids.into_iter()
            .map(|id| {
                let timer = self
                    .records
                    .remove(&id)
                    .expect("timer indexed by recipient");
                timer.task.abort();
                timer
            })
            .collect()
    }

    fn query(&mut self, id: u64, cancel: bool, retired: &mut Vec<TimerRecord<M>>) -> Option<u64> {
        if cancel {
            let timer = self.remove(id)?;
            timer.task.abort();
            let remaining = timer.remaining();
            retired.push(timer);
            Some(remaining)
        } else {
            self.records.get(&id).map(TimerRecord::remaining)
        }
    }
}

impl<M> TimerRecord<M> {
    fn remaining(&self) -> u64 {
        let remaining = self.deadline.saturating_duration_since(Instant::now());
        u64::try_from(remaining.as_nanos().div_ceil(1_000_000))
            .expect("a timer duration is at most u64 milliseconds")
    }
}

impl<M: Send + 'static, R: ExitReason, D: Default> Actor<M, R, D> {
    pub fn start_process_timer(
        &self,
        recipient: TimerRecipient,
        deadline: Instant,
        message: impl FnOnce(ActorReference) -> M,
    ) -> io::Result<ActorReference> {
        let reference = self.make_ref()?;
        let message = message(reference);
        let mut tasks = self.system.tasks.lock().unwrap();
        if let TimerRecipient::Process(pid) = recipient
            && (pid.runtime != self.system.identity || !tasks.endpoints.contains_key(&pid.process))
        {
            return Ok(reference);
        }
        let system = Arc::downgrade(&self.system);
        let task = tokio::spawn(async move {
            tokio::time::sleep_until(deadline).await;
            if let Some(system) = system.upgrade() {
                deliver_timer(&system, reference);
            }
        });
        tasks.timers.insert(
            reference.value,
            TimerRecord {
                recipient,
                deadline,
                message,
                task: task.abort_handle(),
            },
        );
        Ok(reference)
    }

    pub fn read_process_timer(&self, reference: ActorReference) -> Option<u64> {
        self.query_process_timer(reference, false)
    }

    pub fn cancel_process_timer(&self, reference: ActorReference) -> Option<u64> {
        self.query_process_timer(reference, true)
    }

    fn query_process_timer(&self, reference: ActorReference, cancel: bool) -> Option<u64> {
        let mut tasks = self.system.tasks.lock().unwrap();
        let mut retired = tasks.service_timer_requests(self.system.identity);
        let remaining = (reference.runtime == self.system.identity)
            .then(|| tasks.timers.query(reference.value, cancel, &mut retired))
            .flatten();
        drop(tasks);
        drop(retired);
        remaining
    }

    pub fn request_process_timer(
        &self,
        reference: ActorReference,
        cancel: bool,
        reply: Option<TimerReply<M>>,
    ) {
        let mut tasks = self.system.tasks.lock().unwrap();
        tasks.timers.requests.push_back(TimerRequest {
            caller: self.pid(),
            reference,
            cancel,
            reply,
        });
        if !tasks.timers.servicing_requests {
            tasks.timers.servicing_requests = true;
            let system = Arc::downgrade(&self.system);
            tokio::spawn(async move {
                if let Some(system) = system.upgrade() {
                    let retired = {
                        let mut tasks = system.tasks.lock().unwrap();
                        let retired = tasks.service_timer_requests(system.identity);
                        tasks.timers.servicing_requests = false;
                        retired
                    };
                    drop(retired);
                }
            });
        }
    }
}

impl<M, R: ExitReason> ActorTasks<M, R> {
    fn service_timer_requests(&mut self, identity: u64) -> Vec<TimerRecord<M>> {
        let mut retired = Vec::new();
        while let Some(request) = self.timers.requests.pop_front() {
            let remaining = (request.reference.runtime == identity)
                .then(|| {
                    self.timers
                        .query(request.reference.value, request.cancel, &mut retired)
                })
                .flatten();
            if let Some(reply) = request.reply
                && let Some(caller) = self.endpoints.get(&request.caller.process)
            {
                caller
                    .endpoint
                    .post_message(reply(request.reference, remaining));
            }
        }
        retired
    }
}

fn deliver_timer<M, R: ExitReason>(system: &ActorSystem<M, R>, reference: ActorReference) {
    let mut tasks = system.tasks.lock().unwrap();
    let Some(timer) = tasks.timers.remove(reference.value) else {
        return;
    };
    let recipient = match timer.recipient {
        TimerRecipient::Process(pid) => Some(pid),
        TimerRecipient::Name(name) => tasks.names.get(name).copied(),
    };
    if let Some(process) = recipient.and_then(|pid| tasks.endpoints.get(&pid.process)) {
        process.endpoint.post_message(timer.message);
    } else {
        drop(tasks);
        drop(timer.message);
    }
}
