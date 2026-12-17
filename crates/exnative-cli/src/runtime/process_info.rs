#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ProcessInfoField {
    RegisteredName,
    TrapExit,
    Links,
    MonitoredBy,
    Monitors,
    #[cfg(feature = "actor-group-leader")]
    GroupLeader,
    MessageQueueLen,
    #[cfg(feature = "actor-location")]
    CurrentFunction,
    #[cfg(feature = "actor-location")]
    InitialCall,
    Dictionary,
    #[cfg(feature = "actor-status")]
    Status,
    #[cfg(feature = "actor-saved-calls")]
    LastCalls,
}

pub enum ProcessInfoValue {
    RegisteredName(Option<&'static str>),
    TrapExit(bool),
    Links(Vec<ActorId>),
    MonitoredBy(Vec<ActorId>),
    Monitors(Vec<MonitoredProcess>),
    #[cfg(feature = "actor-group-leader")]
    GroupLeader(ActorId),
    MessageQueueLen(usize),
    #[cfg(feature = "actor-location")]
    CurrentFunction(Location),
    #[cfg(feature = "actor-location")]
    InitialCall(Location),
    Dictionary(Arc<dyn std::any::Any + Send + Sync>),
    #[cfg(feature = "actor-status")]
    Status(&'static str),
    #[cfg(feature = "actor-saved-calls")]
    LastCalls(Option<Vec<SavedCall>>),
}

pub enum MonitoredProcess {
    Pid(ActorId),
    Registered(&'static str),
}

impl<M, R: ExitReason, D: Default> Actor<M, R, D> {
    pub fn process_registered_name(&self, pid: ActorId) -> Option<Option<&'static str>> {
        self.read_process(pid, |_, process| process.name)
    }

    #[cfg(feature = "actor-status")]
    pub fn process_status(&self, pid: ActorId) -> Option<&'static str> {
        self.read_process(pid, |_, process| process.signals.status.read())
    }

    pub fn process_trap_exit(&self, pid: ActorId) -> Option<bool> {
        self.read_process(pid, |_, process| process.trap_exit)
    }

    pub fn process_links(&self, pid: ActorId) -> Option<Vec<ActorId>> {
        self.read_process(pid, |_, process| Self::linked_processes(pid, process))
    }

    pub fn process_monitored_by(&self, pid: ActorId) -> Option<Vec<ActorId>> {
        self.read_process(pid, Self::monitor_observers)
    }

    pub fn process_monitors(&self, pid: ActorId) -> Option<Vec<MonitoredProcess>> {
        self.read_process(pid, Self::monitor_subjects)
    }

    pub fn process_message_count(&self, pid: ActorId) -> Option<usize> {
        if pid.runtime != self.system.identity {
            return None;
        }
        let mut rejected = Vec::new();
        let mut tasks = self.system.tasks.lock().unwrap();
        let count = self.message_count_locked(pid, &mut tasks, &mut rejected);
        drop(tasks);
        drop(rejected);
        count
    }

    pub fn process_info_snapshot(
        &self,
        pid: ActorId,
        fields: &[ProcessInfoField],
    ) -> Option<Vec<ProcessInfoValue>> {
        if pid.runtime != self.system.identity {
            return None;
        }
        let mut rejected = Vec::new();
        let mut tasks = self.system.tasks.lock().unwrap();
        let message_count = if fields.contains(&ProcessInfoField::MessageQueueLen) {
            Some(self.message_count_locked(pid, &mut tasks, &mut rejected)?)
        } else {
            None
        };
        let record = tasks.endpoints.get(&pid.process)?;
        #[cfg(feature = "actor-status")]
        let mut status = None;
        #[cfg(feature = "actor-saved-calls")]
        let mut calls = None;
        #[cfg(feature = "actor-location")]
        let mut location = None;
        let values = fields
            .iter()
            .map(|field| match field {
                ProcessInfoField::RegisteredName => ProcessInfoValue::RegisteredName(record.name),
                ProcessInfoField::TrapExit => ProcessInfoValue::TrapExit(record.trap_exit),
                ProcessInfoField::Links => ProcessInfoValue::Links(Self::linked_processes(pid, record)),
                ProcessInfoField::MonitoredBy => ProcessInfoValue::MonitoredBy(Self::monitor_observers(&tasks, record)),
                ProcessInfoField::Monitors => ProcessInfoValue::Monitors(Self::monitor_subjects(&tasks, record)),
                #[cfg(feature = "actor-group-leader")]
                ProcessInfoField::GroupLeader => ProcessInfoValue::GroupLeader(record.group_leader),
                ProcessInfoField::MessageQueueLen => ProcessInfoValue::MessageQueueLen(message_count.expect("requested queue length")),
                #[cfg(feature = "actor-location")]
                ProcessInfoField::CurrentFunction => ProcessInfoValue::CurrentFunction(*location.get_or_insert_with(|| record.signals.current_function())),
                #[cfg(feature = "actor-location")]
                ProcessInfoField::InitialCall => ProcessInfoValue::InitialCall(record.signals.initial_call()),
                ProcessInfoField::Dictionary => ProcessInfoValue::Dictionary(record.dictionary.clone()),
                #[cfg(feature = "actor-status")]
                ProcessInfoField::Status => ProcessInfoValue::Status(*status.get_or_insert_with(|| record.signals.status.read())),
                #[cfg(feature = "actor-saved-calls")]
                ProcessInfoField::LastCalls => ProcessInfoValue::LastCalls(calls.get_or_insert_with(|| record.signals.history.lock().unwrap().snapshot()).clone()),
            })
            .collect();
        drop(tasks);
        drop(rejected);
        Some(values)
    }

    fn linked_processes(pid: ActorId, process: &ProcessRecord<M, R>) -> Vec<ActorId> {
        process.links.keys().map(|&process| ActorId {
            runtime: pid.runtime,
            process,
        }).collect()
    }

    fn monitor_observers(tasks: &ActorTasks<M, R>, process: &ProcessRecord<M, R>) -> Vec<ActorId> {
        process.watched_by.iter().map(|id| tasks.monitors[id].observer).collect()
    }

    fn monitor_subjects(
        tasks: &ActorTasks<M, R>,
        process: &ProcessRecord<M, R>,
    ) -> Vec<MonitoredProcess> {
        process
            .watching
            .iter()
            .map(|id| {
                let monitor = &tasks.monitors[id];
                match monitor.kind {
                    MonitorKind::Process | MonitorKind::Call => {
                        MonitoredProcess::Pid(monitor.subject)
                    }
                    MonitorKind::Registered(name) => MonitoredProcess::Registered(name),
                }
            })
            .collect()
    }

    fn message_count_locked(
        &self,
        pid: ActorId,
        tasks: &mut ActorTasks<M, R>,
        _rejected: &mut Vec<Message<M>>,
    ) -> Option<usize> {
        let mailbox = tasks
            .endpoints
            .get(&pid.process)?
            .endpoint
            .mailbox
            .upgrade()?;
        let mut queue = mailbox.queue.lock().unwrap();
        let pending = queue.as_mut()?;
        #[cfg(not(feature = "actor-aliases"))]
        let count = pending.len();
        #[cfg(feature = "actor-aliases")]
        let (count, admission) = {
            let admission = pending.admit(&self.system.aliases, Deadline::Infinite);
            let count = pending.ready.iter().map(VecDeque::len).sum();
            (count, admission)
        };
        drop(queue);
        #[cfg(feature = "actor-aliases")]
        {
            for reference in admission.retired {
                tasks.remove_monitor(reference.get());
            }
            _rejected.extend(admission.rejected);
        }
        Some(count)
    }

    /// The dictionary of `pid`, or `None` when no such process is alive on
    /// this runtime. The task table's lock is released before the caller
    /// locks a cell.
    pub fn process_dictionary(&self, pid: ActorId) -> Option<Arc<D>>
    where
        D: Send + Sync + 'static,
    {
        let shared = self.read_process(pid, |_, record| record.dictionary.clone())?;
        Some(
            shared
                .downcast::<D>()
                .unwrap_or_else(|_| unreachable!("every process of a program has its dictionary type")),
        )
    }

    fn read_process<T>(
        &self,
        pid: ActorId,
        snapshot: impl FnOnce(&ActorTasks<M, R>, &ProcessRecord<M, R>) -> T,
    ) -> Option<T> {
        if pid.runtime != self.system.identity {
            return None;
        }
        let tasks = self.system.tasks.lock().unwrap();
        tasks
            .endpoints
            .get(&pid.process)
            .map(|record| snapshot(&tasks, record))
    }
}
