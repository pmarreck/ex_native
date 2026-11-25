use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::future::Future;
use std::io;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::Duration;

use tokio::sync::{Mutex as AsyncMutex, Notify, oneshot};
use tokio::task::AbortHandle;
use tokio::time::{Instant, timeout_at};

pub fn run_root<T>(entry: impl Future<Output = T>) -> std::io::Result<T> {
    run_actors::<(), _, _>(move |_| entry)
}

pub fn run_actors<M, F, T>(entry: impl FnOnce(Actor<M>) -> F) -> io::Result<T>
where
    F: Future<Output = T>,
{
    static RUNTIMES: AtomicU64 = AtomicU64::new(1);
    let system = Arc::new(ActorSystem {
        identity: fresh_id(&RUNTIMES)?,
        next_process: AtomicU64::new(1),
        next_reference: AtomicU64::new(1),
        tasks: Mutex::new(ActorTasks {
            closing: false,
            active: BTreeMap::new(),
            endpoints: BTreeMap::new(),
            names: BTreeMap::new(),
            monitors: BTreeMap::new(),
        }),
        completed: Notify::new(),
    });
    let root = Actor::new(system.clone())?;
    system
        .tasks
        .lock()
        .unwrap()
        .endpoints
        .insert(root.pid().process, root.record());
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_time()
        .build()?;
    let (result, closed) = runtime.block_on(async {
        let result = entry(root).await;
        (result, system.shutdown().await)
    });
    if !closed {
        runtime.shutdown_background();
        return Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "actor shutdown timed out",
        ));
    }
    Ok(result)
}

fn fresh_id(next: &AtomicU64) -> io::Result<u64> {
    next.try_update(Ordering::Relaxed, Ordering::Relaxed, |value| {
        value.checked_add(1)
    })
    .map_err(|_| io::Error::other("actor identity space exhausted"))
}

struct ActorSystem<M> {
    identity: u64,
    next_process: AtomicU64,
    next_reference: AtomicU64,
    tasks: Mutex<ActorTasks<M>>,
    completed: Notify,
}

struct ActorTasks<M> {
    closing: bool,
    active: BTreeMap<u64, AbortHandle>,
    endpoints: BTreeMap<u64, ProcessRecord<M>>,
    names: BTreeMap<&'static str, ActorId>,
    monitors: BTreeMap<u64, Monitor<M>>,
}

struct ProcessRecord<M> {
    endpoint: Pid<M>,
    name: Option<&'static str>,
    watching: BTreeSet<u64>,
    watched_by: BTreeSet<u64>,
}

type DownMessage<M> = fn(ActorReference, ActorId, &'static str) -> M;

struct Monitor<M> {
    reference: ActorReference,
    observer: ActorId,
    subject: ActorId,
    message: DownMessage<M>,
}

impl<M> ActorTasks<M> {
    fn add_monitor(&mut self, monitor: Monitor<M>) {
        let id = monitor.reference.value;
        self.endpoints
            .get_mut(&monitor.subject.process)
            .expect("monitor subject is running")
            .watched_by
            .insert(id);
        self.endpoints
            .get_mut(&monitor.observer.process)
            .expect("monitor observer is running")
            .watching
            .insert(id);
        self.monitors.insert(id, monitor);
    }

    fn remove_monitor(&mut self, id: u64) -> Option<Monitor<M>> {
        let monitor = self.monitors.remove(&id)?;
        if let Some(observer) = self.endpoints.get_mut(&monitor.observer.process) {
            observer.watching.remove(&id);
        }
        if let Some(subject) = self.endpoints.get_mut(&monitor.subject.process) {
            subject.watched_by.remove(&id);
        }
        Some(monitor)
    }
}

impl<M> ActorSystem<M> {
    async fn shutdown(&self) -> bool {
        {
            let mut tasks = self.tasks.lock().unwrap();
            tasks.closing = true;
            for child in tasks.active.values() {
                child.abort();
            }
        }
        tokio::time::timeout(Duration::from_secs(1), async {
            while !self.tasks.lock().unwrap().active.is_empty() {
                self.completed.notified().await;
            }
        })
        .await
        .is_ok()
    }
}

struct ChildCompletion<M> {
    system: Arc<ActorSystem<M>>,
    process: u64,
}

impl<M> Drop for ChildCompletion<M> {
    fn drop(&mut self) {
        self.system
            .tasks
            .lock()
            .unwrap()
            .active
            .remove(&self.process);
        self.system.completed.notify_one();
    }
}

pub struct Actor<M> {
    system: Arc<ActorSystem<M>>,
    endpoint: Pid<M>,
    inbox: AsyncMutex<Inbox<M>>,
    exit_reason: OnceLock<&'static str>,
}

impl<M> Actor<M> {
    fn new(system: Arc<ActorSystem<M>>) -> io::Result<Self> {
        let id = ActorId {
            runtime: system.identity,
            process: fresh_id(&system.next_process)?,
        };
        let (inbox, endpoint) = Inbox::new(id);
        Ok(Self {
            system,
            endpoint,
            inbox: AsyncMutex::new(inbox),
            exit_reason: OnceLock::new(),
        })
    }

    pub fn pid(&self) -> ActorId {
        self.endpoint.id()
    }

    fn record(&self) -> ProcessRecord<M> {
        ProcessRecord {
            endpoint: self.endpoint.clone(),
            name: None,
            watching: BTreeSet::new(),
            watched_by: BTreeSet::new(),
        }
    }

    pub fn make_ref(&self) -> io::Result<ActorReference> {
        Ok(ActorReference {
            runtime: self.system.identity,
            value: fresh_id(&self.system.next_reference)?,
        })
    }

    pub fn is_alive(&self, pid: ActorId) -> bool {
        self.system.identity == pid.runtime
            && self
                .system
                .tasks
                .lock()
                .unwrap()
                .endpoints
                .contains_key(&pid.process)
    }

    pub fn mark_exit(&self, reason: &'static str) {
        let _ = self.exit_reason.set(reason);
    }

    pub fn monitor(&self, pid: ActorId, message: DownMessage<M>) -> io::Result<ActorReference> {
        let reference = self.make_ref()?;
        let mut tasks = self.system.tasks.lock().unwrap();
        if pid.runtime == self.system.identity && tasks.endpoints.contains_key(&pid.process) {
            tasks.add_monitor(Monitor {
                reference,
                observer: self.pid(),
                subject: pid,
                message,
            });
        } else {
            self.endpoint.post(message(reference, pid, "noproc"));
        }
        Ok(reference)
    }

    pub fn demonitor(&self, reference: ActorReference) -> bool {
        if reference.runtime != self.system.identity {
            return false;
        }
        let mut tasks = self.system.tasks.lock().unwrap();
        if tasks
            .monitors
            .get(&reference.value)
            .is_some_and(|monitor| monitor.observer == self.pid())
        {
            tasks.remove_monitor(reference.value);
            true
        } else {
            false
        }
    }

    pub fn flush_monitor(&self, predicate: impl FnMut(&M) -> bool) {
        self.endpoint.remove_first(predicate);
    }

    pub fn register(&self, pid: ActorId, name: &'static str) -> Result<(), RegisterError> {
        if matches!(name, "undefined" | "nil" | "true" | "false") {
            return Err(RegisterError::Reserved);
        }
        if pid.runtime != self.system.identity {
            return Err(RegisterError::Unavailable);
        }
        let mut tasks = self.system.tasks.lock().unwrap();
        if tasks.names.contains_key(name) {
            return Err(RegisterError::Unavailable);
        }
        let process = tasks
            .endpoints
            .get_mut(&pid.process)
            .ok_or(RegisterError::Unavailable)?;
        if process.name.is_some() {
            return Err(RegisterError::Unavailable);
        }
        process.name = Some(name);
        tasks.names.insert(name, pid);
        Ok(())
    }

    pub fn whereis(&self, name: &str) -> Option<ActorId> {
        self.system.tasks.lock().unwrap().names.get(name).copied()
    }

    pub fn unregister(&self, name: &str) -> bool {
        let mut tasks = self.system.tasks.lock().unwrap();
        let Some(pid) = tasks.names.remove(name) else {
            return false;
        };
        tasks
            .endpoints
            .get_mut(&pid.process)
            .expect("registered process record")
            .name = None;
        true
    }

    pub fn post(&self, recipient: ActorId, value: M) {
        if recipient.runtime != self.system.identity {
            return;
        }
        let endpoint = self
            .system
            .tasks
            .lock()
            .unwrap()
            .endpoints
            .get(&recipient.process)
            .map(|record| record.endpoint.clone());
        if let Some(endpoint) = endpoint {
            endpoint.post(value);
        }
    }

    pub async fn receive<T>(
        &self,
        deadline: Deadline,
        select: impl FnMut(&M) -> Option<T>,
    ) -> Option<T>
    where
        M: Clone,
    {
        self.inbox.lock().await.receive(deadline, select).await
    }
}

impl<M> Drop for Actor<M> {
    fn drop(&mut self) {
        let mut tasks = self.system.tasks.lock().unwrap();
        let Some(process) = tasks.endpoints.remove(&self.pid().process) else {
            return;
        };
        if let Some(name) = process.name {
            tasks.names.remove(name);
        }
        for id in process.watching {
            tasks.remove_monitor(id);
        }
        let reason = self.exit_reason.get().copied().unwrap_or(if tasks.closing {
            "shutdown"
        } else {
            "normal"
        });
        for id in process.watched_by {
            if let Some(monitor) = tasks.remove_monitor(id)
                && let Some(observer) = tasks.endpoints.get(&monitor.observer.process)
            {
                // A demonitor that follows this registry update can flush the
                // notification that has just been posted.
                observer
                    .endpoint
                    .post((monitor.message)(monitor.reference, self.pid(), reason));
            }
        }
    }
}

impl<M: Send + 'static> Actor<M> {
    pub fn spawn<F, T>(
        &self,
        entry: impl FnOnce(Actor<M>) -> F + Send + 'static,
    ) -> io::Result<ActorId>
    where
        F: Future<Output = T> + Send,
    {
        self.spawn_task(entry, None)
    }

    pub fn spawn_monitor<F, T>(
        &self,
        entry: impl FnOnce(Actor<M>) -> F + Send + 'static,
        message: DownMessage<M>,
    ) -> io::Result<(ActorId, ActorReference)>
    where
        F: Future<Output = T> + Send,
    {
        let reference = self.make_ref()?;
        let pid = self.spawn_task(entry, Some((reference, message)))?;
        Ok((pid, reference))
    }

    fn spawn_task<F, T>(
        &self,
        entry: impl FnOnce(Actor<M>) -> F + Send + 'static,
        monitor: Option<(ActorReference, DownMessage<M>)>,
    ) -> io::Result<ActorId>
    where
        F: Future<Output = T> + Send,
    {
        let child = Self::new(self.system.clone())?;
        let pid = child.pid();
        let (start, ready) = oneshot::channel();
        let mut tasks = self.system.tasks.lock().unwrap();
        if tasks.closing {
            return Err(io::Error::other("actor runtime is shutting down"));
        }
        let completion = ChildCompletion {
            system: self.system.clone(),
            process: pid.process,
        };
        tasks.endpoints.insert(pid.process, child.record());
        if let Some((reference, message)) = monitor {
            tasks.add_monitor(Monitor {
                reference,
                observer: self.pid(),
                subject: pid,
                message,
            });
        }
        let task = tokio::spawn(async move {
            let _completion = completion;
            if ready.await.is_ok() {
                entry(child).await;
            }
        });
        tasks.active.insert(pid.process, task.abort_handle());
        drop(tasks);
        let _ = start.send(());
        Ok(pid)
    }
}

pub async fn wait(milliseconds: Option<u64>) {
    match milliseconds {
        Some(0) => {}
        Some(value) => tokio::time::sleep(std::time::Duration::from_millis(value)).await,
        None => std::future::pending().await,
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ActorId {
    pub runtime: u64,
    pub process: u64,
}

impl std::fmt::Display for ActorId {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "#PID<0.{}.0>", self.process)
    }
}

pub enum RegisterError {
    Reserved,
    Unavailable,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ActorReference {
    runtime: u64,
    value: u64,
}

pub struct Pid<M> {
    id: ActorId,
    mailbox: Weak<Mailbox<M>>,
}

struct Mailbox<M> {
    ready: Notify,
    queue: Mutex<Option<VecDeque<Message<M>>>>,
}

struct Message<M> {
    accepted: Instant,
    value: M,
}

pub struct Inbox<M> {
    mailbox: Arc<Mailbox<M>>,
}

#[derive(Clone, Copy)]
pub enum Deadline {
    Immediate,
    At(Instant),
    Infinite,
}

impl Deadline {
    pub fn after(milliseconds: Option<u64>) -> Self {
        match milliseconds {
            None => Self::Infinite,
            Some(0) => Self::Immediate,
            Some(value) => Self::At(Instant::now() + Duration::from_millis(value)),
        }
    }
}

impl<M> Pid<M> {
    pub fn id(&self) -> ActorId {
        self.id
    }

    pub fn send(&self, value: M) -> M
    where
        M: Clone,
    {
        self.enqueue(|| value.clone());
        value
    }

    pub fn post(&self, value: M) {
        self.enqueue(|| value);
    }

    fn enqueue(&self, value: impl FnOnce() -> M) {
        if let Some(mailbox) = self.mailbox.upgrade() {
            let mut queue = mailbox.queue.lock().unwrap();
            if let Some(queue) = queue.as_mut() {
                queue.push_back(Message {
                    accepted: Instant::now(),
                    value: value(),
                });
                mailbox.ready.notify_one();
            }
        }
    }

    fn remove_first(&self, mut predicate: impl FnMut(&M) -> bool) {
        if let Some(mailbox) = self.mailbox.upgrade() {
            let removed = {
                let mut queue = mailbox.queue.lock().unwrap();
                queue.as_mut().and_then(|queue| {
                    let index = queue.iter().position(|message| predicate(&message.value))?;
                    queue.remove(index)
                })
            };
            drop(removed);
        }
    }
}

impl<M> Clone for Pid<M> {
    fn clone(&self) -> Self {
        Self {
            id: self.id,
            mailbox: self.mailbox.clone(),
        }
    }
}

impl<M> PartialEq for Pid<M> {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl<M> Eq for Pid<M> {}

impl<M> Inbox<M> {
    pub fn new(id: ActorId) -> (Self, Pid<M>) {
        let mailbox = Arc::new(Mailbox {
            ready: Notify::new(),
            queue: Mutex::new(Some(VecDeque::new())),
        });
        let pid = Pid {
            id,
            mailbox: Arc::downgrade(&mailbox),
        };
        (Self { mailbox }, pid)
    }

    pub async fn receive<T>(
        &mut self,
        deadline: Deadline,
        mut select: impl FnMut(&M) -> Option<T>,
    ) -> Option<T>
    where
        M: Clone,
    {
        let initial_count = match deadline {
            Deadline::Immediate => self.mailbox.queue.lock().unwrap().as_ref().unwrap().len(),
            _ => usize::MAX,
        };
        let mut scanned = 0;
        loop {
            while scanned < initial_count {
                let candidate = {
                    let queue = self.mailbox.queue.lock().unwrap();
                    match (queue.as_ref().unwrap().get(scanned), deadline) {
                        (Some(message), Deadline::At(at)) if message.accepted > at => return None,
                        (None, Deadline::At(at)) if Instant::now() >= at => {
                            // An empty scan and its deadline check share the
                            // lock with enqueue, so an eligible send cannot
                            // slip between the two.
                            return None;
                        }
                        (message, _) => message.map(|message| message.value.clone()),
                    }
                };
                let Some(candidate) = candidate else {
                    break;
                };
                if let Some(result) = select(&candidate) {
                    let selected = self
                        .mailbox
                        .queue
                        .lock()
                        .unwrap()
                        .as_mut()
                        .unwrap()
                        .remove(scanned);
                    drop(selected);
                    return Some(result);
                }
                scanned += 1;
            }

            // Each Inbox owns the only receiver. notify_one stores a permit
            // when a send wins the race between scanning and registering.
            match deadline {
                Deadline::Immediate => return None,
                Deadline::At(at) => {
                    let _ = timeout_at(at, self.mailbox.ready.notified()).await;
                }
                Deadline::Infinite => self.mailbox.ready.notified().await,
            }
        }
    }
}

impl<M> Drop for Inbox<M> {
    fn drop(&mut self) {
        // Taking the queue marks the mailbox closed under the same lock as send.
        // Drop queued values outside that lock.
        let queued = self.mailbox.queue.lock().unwrap().take();
        drop(queued);
    }
}
