#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ProcessInfoField {
    ErrorHandler,
    Priority,
    GarbageCollection,
    Suspending,
    HeapSize,
    TotalHeapSize,
    #[cfg(feature = "actor-location")]
    StackSize,
    #[cfg(feature = "actor-location")]
    Reductions,
    RegisteredName,
    TrapExit,
    Links,
    MonitoredBy,
    Monitors,
    #[cfg(feature = "actor-group-leader")]
    GroupLeader,
    MessageQueueLen,
    Messages,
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
    ErrorHandler(&'static str),
    Priority(&'static str),
    GarbageCollection,
    Suspending,
    HeapSize(usize),
    TotalHeapSize(usize),
    #[cfg(feature = "actor-location")]
    StackSize(usize),
    #[cfg(feature = "actor-location")]
    Reductions(usize),
    RegisteredName(Option<&'static str>),
    TrapExit(bool),
    Links(Vec<ActorId>),
    MonitoredBy(Vec<ActorId>),
    Monitors(Vec<MonitoredProcess>),
    #[cfg(feature = "actor-group-leader")]
    GroupLeader(ActorId),
    MessageQueueLen(usize),
    Messages(Box<dyn std::any::Any + Send>),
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
        let count = self
            .mailbox_usage_locked(pid, &mut tasks, Some(&mut rejected))
            .map(|usage| usage.0);
        drop(tasks);
        drop(rejected);
        count
    }

    /// The messages that `pid` has not received, in the order of its queue.
    /// They stay there. O(messages), with one clone of each.
    pub fn process_messages(&self, pid: ActorId) -> Option<Vec<M>>
    where
        M: Clone,
    {
        if pid.runtime != self.system.identity {
            return None;
        }
        let mut rejected = Vec::new();
        let mut tasks = self.system.tasks.lock().unwrap();
        let messages = self.waiting_messages_locked(pid, &mut tasks, &mut rejected);
        drop(tasks);
        drop(rejected);
        messages
    }

    pub fn process_info_snapshot(
        &self,
        pid: ActorId,
        fields: &[ProcessInfoField],
    ) -> Option<Vec<ProcessInfoValue>>
    where
        M: Clone + Send + 'static,
    {
        if pid.runtime != self.system.identity {
            return None;
        }
        let mut rejected = Vec::new();
        let mut tasks = self.system.tasks.lock().unwrap();
        let messages = if fields.contains(&ProcessInfoField::Messages) {
            Some(self.waiting_messages_locked(pid, &mut tasks, &mut rejected)?)
        } else {
            None
        };
        let mut mailbox = if fields.contains(&ProcessInfoField::MessageQueueLen) {
            Some(self.mailbox_usage_locked(pid, &mut tasks, Some(&mut rejected))?)
        } else if fields.iter().any(|field| {
            matches!(field, ProcessInfoField::HeapSize | ProcessInfoField::TotalHeapSize)
        }) {
            // Heap inspection must not deliver a pending alias or retire a monitor.
            // A closed mailbox owns no slots even if its record still exists.
            Some(self.mailbox_usage_locked(pid, &mut tasks, None).unwrap_or_default())
        } else {
            None
        };
        if let (Some(messages), Some((count, _))) = (&messages, &mut mailbox) {
            // A message can arrive between the two readings.
            *count = messages.len();
        }
        let record = tasks.endpoints.get(&pid.process)?;
        #[cfg(feature = "actor-status")]
        let mut status = None;
        #[cfg(feature = "actor-saved-calls")]
        let mut calls = None;
        #[cfg(feature = "actor-location")]
        let mut activity_snapshot = None;
        #[cfg(feature = "actor-location")]
        let mut activity =
            || *activity_snapshot.get_or_insert_with(|| *record.signals.location.lock().unwrap());
        // Shallow actor-owned storage in machine words. Never charge a
        // shared payload to every actor that holds a reference to it.
        let heap_words = |slots: usize| {
            let bytes = std::mem::size_of_val(record)
                + std::mem::size_of_val(record.signals.as_ref())
                + std::mem::size_of_val(record.dictionary.as_ref())
                + std::mem::size_of::<Mailbox<M>>()
                + slots * std::mem::size_of::<Message<M>>();
            bytes.div_ceil(std::mem::size_of::<usize>())
        };
        let values = fields
            .iter()
            .map(|field| match field {
                ProcessInfoField::ErrorHandler => ProcessInfoValue::ErrorHandler("error_handler"),
                ProcessInfoField::Priority => ProcessInfoValue::Priority("normal"),
                ProcessInfoField::GarbageCollection => ProcessInfoValue::GarbageCollection,
                ProcessInfoField::Suspending => ProcessInfoValue::Suspending,
                ProcessInfoField::HeapSize => {
                    ProcessInfoValue::HeapSize(heap_words(mailbox.expect("heap snapshot").0))
                }
                ProcessInfoField::TotalHeapSize => {
                    ProcessInfoValue::TotalHeapSize(heap_words(mailbox.expect("heap snapshot").1))
                }
                #[cfg(feature = "actor-location")]
                ProcessInfoField::StackSize => ProcessInfoValue::StackSize(activity().frames),
                #[cfg(feature = "actor-location")]
                ProcessInfoField::Reductions => ProcessInfoValue::Reductions(activity().entries),
                ProcessInfoField::RegisteredName => ProcessInfoValue::RegisteredName(record.name),
                ProcessInfoField::TrapExit => ProcessInfoValue::TrapExit(record.trap_exit),
                ProcessInfoField::Links => {
                    ProcessInfoValue::Links(Self::linked_processes(pid, record))
                }
                ProcessInfoField::MonitoredBy => {
                    ProcessInfoValue::MonitoredBy(Self::monitor_observers(&tasks, record))
                }
                ProcessInfoField::Monitors => {
                    ProcessInfoValue::Monitors(Self::monitor_subjects(&tasks, record))
                }
                #[cfg(feature = "actor-group-leader")]
                ProcessInfoField::GroupLeader => ProcessInfoValue::GroupLeader(record.group_leader),
                ProcessInfoField::MessageQueueLen => {
                    ProcessInfoValue::MessageQueueLen(mailbox.expect("requested queue length").0)
                }
                ProcessInfoField::Messages => ProcessInfoValue::Messages(Box::new(
                    messages.clone().expect("requested messages"),
                )),
                #[cfg(feature = "actor-location")]
                ProcessInfoField::CurrentFunction => ProcessInfoValue::CurrentFunction(
                    activity()
                        .location
                        .unwrap_or_else(|| record.signals.initial_call()),
                ),
                #[cfg(feature = "actor-location")]
                ProcessInfoField::InitialCall => {
                    ProcessInfoValue::InitialCall(record.signals.initial_call())
                }
                ProcessInfoField::Dictionary => {
                    ProcessInfoValue::Dictionary(record.dictionary.clone())
                }
                #[cfg(feature = "actor-status")]
                ProcessInfoField::Status => ProcessInfoValue::Status(
                    *status.get_or_insert_with(|| record.signals.status.read()),
                ),
                #[cfg(feature = "actor-saved-calls")]
                ProcessInfoField::LastCalls => ProcessInfoValue::LastCalls(
                    calls
                        .get_or_insert_with(|| record.signals.history.lock().unwrap().snapshot())
                        .clone(),
                ),
            })
            .collect();
        drop(tasks);
        drop(rejected);
        Some(values)
    }

    fn linked_processes(pid: ActorId, process: &ProcessRecord<M, R>) -> Vec<ActorId> {
        process
            .links
            .keys()
            .map(|&process| ActorId {
                runtime: pid.runtime,
                process,
            })
            .collect()
    }

    fn monitor_observers(tasks: &ActorTasks<M, R>, process: &ProcessRecord<M, R>) -> Vec<ActorId> {
        process
            .watched_by
            .iter()
            .map(|id| tasks.monitors[id].observer)
            .collect()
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

    fn waiting_messages_locked(
        &self,
        pid: ActorId,
        tasks: &mut ActorTasks<M, R>,
        rejected: &mut Vec<Message<M>>,
    ) -> Option<Vec<M>>
    where
        M: Clone,
    {
        // This delivers what waits for an alias or a monitor, as a receive does.
        self.mailbox_usage_locked(pid, tasks, Some(rejected))?;
        let mailbox = tasks.endpoints.get(&pid.process)?.endpoint.mailbox.upgrade()?;
        let queue = mailbox.queue.lock().unwrap();
        let waiting = queue.as_ref()?;
        #[cfg(feature = "actor-aliases")]
        let waiting = waiting.ready.iter().flatten();
        #[cfg(not(feature = "actor-aliases"))]
        let waiting = waiting.iter();
        Some(waiting.map(|message| message.value.clone()).collect())
    }

    fn mailbox_usage_locked(
        &self,
        pid: ActorId,
        tasks: &mut ActorTasks<M, R>,
        _delivery: Option<&mut Vec<Message<M>>>,
    ) -> Option<(usize, usize)> {
        let mailbox = tasks
            .endpoints
            .get(&pid.process)?
            .endpoint
            .mailbox
            .upgrade()?;
        let mut queue = mailbox.queue.lock().unwrap();
        let pending = queue.as_mut()?;
        #[cfg(not(feature = "actor-aliases"))]
        let usage = (pending.len(), pending.capacity());
        #[cfg(feature = "actor-aliases")]
        let (usage, admission) = {
            let admission = _delivery.map(|rejected| {
                (pending.admit(&self.system.aliases, Deadline::Infinite), rejected)
            });
            let count = pending.pending.len()
                + pending.ready.iter().map(VecDeque::len).sum::<usize>();
            let capacity = pending.pending.capacity()
                + pending.ready.iter().map(VecDeque::capacity).sum::<usize>();
            ((count, capacity), admission)
        };
        drop(queue);
        #[cfg(feature = "actor-aliases")]
        if let Some((admission, rejected)) = admission {
            for reference in admission.retired {
                tasks.remove_monitor(reference.get());
            }
            rejected.extend(admission.rejected);
        }
        Some(usage)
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
            shared.downcast::<D>().unwrap_or_else(|_| {
                unreachable!("every process of a program has its dictionary type")
            }),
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
