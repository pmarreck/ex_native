use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::ffi::OsStr;
use std::future::{Future, poll_fn};
use std::io::{self, Write};
use std::num::NonZeroUsize;
use std::panic::{self, AssertUnwindSafe};
use std::pin::pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::task::Poll;
use std::time::Duration;

use tokio::sync::{Mutex as AsyncMutex, Notify, oneshot};
use tokio::task::AbortHandle;
use tokio::time::Instant;
use tokio::time::timeout_at;

pub fn run_root<T>(entry: impl Future<Output = T>) -> io::Result<T> {
    root_result(run_actor_runtime(
        |runtime, system, root: Actor<()>, process, _| {
            Ok(run_root_on_caller(runtime, system, root, process, |_| {
                entry
            }))
        },
    )?)
}

pub fn run_actors<M, F, T>(entry: impl FnOnce(Actor<M>) -> F + Send + 'static) -> io::Result<T>
where
    M: Send + 'static,
    F: Future<Output = T> + Send + 'static,
    T: Send + 'static,
{
    root_result(run_actor_application(entry)?)
}

fn root_result<T>(outcome: RootOutcome<T, &'static str>) -> io::Result<T> {
    match outcome {
        RootOutcome::Completed(result) => Ok(result),
        RootOutcome::Terminated(reason) => {
            Err(io::Error::other(format!("actor root exited: {reason}")))
        }
        RootOutcome::Panicked => Err(io::Error::other("actor application root panicked")),
    }
}

pub enum RootOutcome<T, R> {
    Completed(T),
    Terminated(R),
    Panicked,
}

pub trait ExitReason: Clone + Send + Sync + 'static {
    fn atom(name: &'static str) -> Self;
    fn atom_name(&self) -> Option<&'static str>;
    fn diagnostic(&self) -> String;
}

/// Apart from the other questions, as only servers and supervisors ask.
pub trait ShutdownReason {
    fn is_shutdown(&self) -> bool;
}

impl ExitReason for &'static str {
    fn atom(name: &'static str) -> Self {
        name
    }

    fn atom_name(&self) -> Option<&'static str> {
        Some(*self)
    }

    fn diagnostic(&self) -> String {
        (*self).to_owned()
    }
}

impl ShutdownReason for &'static str {
    fn is_shutdown(&self) -> bool {
        matches!(*self, "normal" | "shutdown")
    }
}

#[derive(Clone, Copy)]
#[allow(dead_code, reason = "each program starts its applications in only some modes")]
pub enum ApplicationMode {
    Temporary,
    Transient,
    Permanent,
}

impl ApplicationMode {
    pub(super) fn stops_runtime<R: ExitReason>(self, reason: &R) -> bool {
        match self {
            Self::Temporary => false,
            Self::Transient => reason.atom_name() != Some("normal"),
            Self::Permanent => true,
        }
    }
}

const ROOT_PROCESS: u64 = 1;
#[cfg(feature = "actor-group-leader")]
const STANDARD_GROUP_LEADER: u64 = 0;
// The process allocator rejects its last value before it can issue it.
#[cfg(feature = "actor-kernel-group-leader")]
const KERNEL_GROUP_LEADER: u64 = u64::MAX;

fn parse_worker_count(name: &str, value: &OsStr) -> io::Result<NonZeroUsize> {
    value
        .to_str()
        .and_then(|value| value.parse().ok())
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("{name} requires a positive integer"),
            )
        })
}

#[derive(Clone, Copy)]
struct SchedulerCount {
    total: NonZeroUsize,
    online: NonZeroUsize,
}

impl SchedulerCount {
    fn all_online(count: NonZeroUsize) -> Self {
        Self {
            total: count,
            online: count,
        }
    }
}

fn worker_count() -> io::Result<Option<SchedulerCount>> {
    const ERLANG_OPTIONS: [&str; 4] = [
        "ERL_ZFLAGS",
        "ERL_FLAGS",
        "ELIXIR_ERL_OPTIONS",
        "ERL_AFLAGS",
    ];
    if let Some(value) = std::env::var_os("EXN_WORKER_THREADS") {
        return parse_worker_count("EXN_WORKER_THREADS", &value)
            .map(SchedulerCount::all_online)
            .map(Some);
    }
    if let Some(count) = ERLANG_OPTIONS
        .iter()
        .find_map(|name| erl_worker_count(&std::env::var(name).ok()?))
    {
        return Ok(Some(count));
    }
    if let Some(value) = std::env::var_os("TOKIO_WORKER_THREADS") {
        return parse_worker_count("TOKIO_WORKER_THREADS", &value)
            .map(SchedulerCount::all_online)
            .map(Some);
    }
    option_env!("EXN_ACTOR_DEFAULT_WORKERS")
        .map(|value| {
            parse_worker_count("built-in worker default", OsStr::new(value))
                .map(SchedulerCount::all_online)
        })
        .transpose()
}

fn erl_worker_count(flags: &str) -> Option<SchedulerCount> {
    // Erlang accepts quoted arguments and backslash escapes outside quotes.
    let mut args = Vec::new();
    let mut argument = String::new();
    let mut quoted = None;
    let mut chars = flags.chars();
    while let Some(character) = chars.next() {
        match quoted {
            Some(delimiter) if delimiter == character => quoted = None,
            Some(_) => argument.push(character),
            None => match character {
                '\'' | '"' => quoted = Some(character),
                '\\' => argument.extend(chars.next()),
                ' ' | '\t' | '\n' | '\r' | '\x0b' | '\x0c' => {
                    if !argument.is_empty() {
                        args.push(std::mem::take(&mut argument));
                    }
                }
                character => argument.push(character),
            },
        }
    }
    args.push(argument);
    let pair = args
        .split(|arg| arg == "-extra")
        .next()?
        .windows(2)
        .rfind(|pair| pair[0] == "+S")?;
    match pair[1].split_once(':') {
        Some(("", online)) => online.parse().ok().map(SchedulerCount::all_online),
        Some((total, online)) => {
            let total = total.parse::<NonZeroUsize>().ok()?;
            let online = online.parse::<NonZeroUsize>().ok()?;
            (online <= total).then_some(SchedulerCount { total, online })
        }
        None => pair[1].parse().ok().map(SchedulerCount::all_online),
    }
}

pub fn run_actor_application<M, R: ExitReason, D, F, T>(
    entry: impl FnOnce(Actor<M, R, D>) -> F + Send + 'static,
) -> io::Result<RootOutcome<T, R>>
where
    M: Send + 'static,
    D: Default + Send + Sync + 'static,
    F: Future<Output = T> + Send + 'static,
    T: Send + 'static,
{
    run_actor_runtime(|runtime, system, root, mut process, single_worker| {
        if single_worker {
            return Ok(run_root_on_caller(runtime, system, root, process, entry));
        }
        runtime.block_on(async {
            // Keep root message handling on the same scheduler as its peers.
            let run = tokio::spawn(async move {
                let result = process.run(|| entry(root)).await;
                complete_root(&mut process, result)
            });
            let result = match run.await {
                Ok(result) => result,
                Err(error) if error.is_panic() => panic::resume_unwind(error.into_panic()),
                Err(error) => return Err(io::Error::other(error)),
            };
            Ok((result, system.shutdown().await))
        })
    })
}

fn run_root_on_caller<M, R: ExitReason, D, F: Future<Output = T>, T>(
    runtime: &tokio::runtime::Runtime,
    system: &ActorSystem<M, R>,
    root: Actor<M, R, D>,
    mut process: ProcessCompletion<M, R>,
    entry: impl FnOnce(Actor<M, R, D>) -> F,
) -> (RootOutcome<T, R>, bool) {
    runtime.block_on(async {
        let result = process.run(|| entry(root)).await;
        let outcome = complete_root(&mut process, result);
        (outcome, system.shutdown().await)
    })
}

fn complete_root<M, R: ExitReason, T>(
    process: &mut ProcessCompletion<M, R>,
    result: Option<T>,
) -> RootOutcome<T, R> {
    match process.finish() {
        Some(reason) => RootOutcome::Terminated(reason),
        None if process.panicked => RootOutcome::Panicked,
        None => RootOutcome::Completed(result.expect("root completed without an exit signal")),
    }
}

fn run_actor_runtime<M, R: ExitReason, D: Default + Send + Sync + 'static, T>(
    run: impl FnOnce(
        &tokio::runtime::Runtime,
        &ActorSystem<M, R>,
        Actor<M, R, D>,
        ProcessCompletion<M, R>,
        bool,
    ) -> io::Result<(RootOutcome<T, R>, bool)>,
) -> io::Result<RootOutcome<T, R>> {
    let configured = worker_count()?;
    #[cfg(feature = "tcp")]
    let exit_timeout = super::tcp_runtime::exit_timeout_from_environment()?;
    let workers = configured
        .map(|count| count.online)
        .or_else(|| std::thread::available_parallelism().ok());
    // EXN_TEST_MULTI_THREAD_SCHEDULER, a switch for tests only, keeps one
    // worker on the multi-thread scheduler, which does a program's work in
    // one order a check can count (tests/snippets/check.sh).
    let single_worker = workers.is_some_and(|workers| workers.get() == 1)
        && std::env::var_os("EXN_TEST_MULTI_THREAD_SCHEDULER").is_none();
    let mut builder = if single_worker {
        // Run the root and its children on one scheduler. Moving every reply
        // between the main thread and a worker is expensive on one CPU.
        tokio::runtime::Builder::new_current_thread()
    } else {
        let mut builder = tokio::runtime::Builder::new_multi_thread();
        if let Some(workers) = workers {
            builder.worker_threads(workers.get());
        }
        builder
    };
    #[cfg(any(feature = "tcp", feature = "udp"))]
    builder.enable_io();
    let runtime = builder.enable_time().build()?;
    let online = runtime.metrics().num_workers();
    let schedulers = (configured.map_or(online, |count| count.total.get()), online);
    install_actor_panic_hook();
    static RUNTIMES: AtomicU64 = AtomicU64::new(1);
    let system = Arc::new(ActorSystem {
        identity: fresh_id(&RUNTIMES)?,
        schedulers,
        next_process: AtomicU64::new(ROOT_PROCESS),
        next_reference: AtomicU64::new(1),
        #[cfg(feature = "actor-aliases")]
        aliases: Arc::new(Mutex::new(AliasRegistry::new())),
        tasks: Mutex::new(ActorTasks {
            closing: false,
            active: BTreeMap::new(),
            endpoints: BTreeMap::new(),
            names: BTreeMap::new(),
            #[cfg(feature = "actor-global")]
            global: GlobalNames::default(),
            monitors: BTreeMap::new(),
            application_failure: None,
            #[cfg(feature = "actor-application-groups")]
            application_groups: BTreeMap::new(),
            #[cfg(feature = "actor-timers")]
            timers: ActorTimers::new(),
            #[cfg(feature = "actor-ets")]
            tables: ActorTables::new(),
        }),
        completed: Notify::new(),
        #[cfg(feature = "actor-application-groups")]
        application_group_changed: Notify::new(),
    });
    let root = Actor::new(system.clone())?;
    #[cfg(feature = "actor-group-leader")]
    let _group_leaders = [
        STANDARD_GROUP_LEADER,
        #[cfg(feature = "actor-kernel-group-leader")]
        KERNEL_GROUP_LEADER,
    ]
    .map(|id| {
        let service = Actor::<M, R, D>::with_id(system.clone(), id);
        system
            .tasks
            .lock()
            .unwrap()
            .endpoints
            .insert(id, service.record());
        service
    });
    let process = root.completion(false);
    system
        .tasks
        .lock()
        .unwrap()
        .endpoints
        .insert(root.pid().process, root.record());
    let (result, closed) = run(&runtime, &system, root, process, single_worker)?;
    #[cfg(feature = "tcp")]
    if closed {
        runtime.block_on(super::tcp_runtime::finish_output(exit_timeout));
    }
    if !closed {
        runtime.shutdown_background();
        return Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "actor shutdown timed out",
        ));
    }
    if let Some((failure, app, reason)) = system.tasks.lock().unwrap().application_failure.take() {
        let reason = reason.diagnostic();
        return Err(io::Error::other(format!("{failure}: {app}: {reason}")));
    }
    Ok(result)
}

thread_local! {
    static CAPTURING_ACTOR_PANIC: Cell<bool> = const { Cell::new(false) };
}

fn install_actor_panic_hook() {
    static INSTALLED: OnceLock<()> = OnceLock::new();
    INSTALLED.get_or_init(|| {
        let previous = panic::take_hook();
        panic::set_hook(Box::new(move |info| {
            if !CAPTURING_ACTOR_PANIC.with(Cell::get) {
                previous(info);
            }
        }));
    });
}

fn catch_actor_panic<T>(body: impl FnOnce() -> T) -> Result<T, ()> {
    CAPTURING_ACTOR_PANIC.with(|capturing| {
        let previous = capturing.replace(true);
        let result = panic::catch_unwind(AssertUnwindSafe(body)).map_err(discard_panic_payload);
        capturing.set(previous);
        result
    })
}

#[cold]
#[inline(never)]
fn discard_panic_payload(payload: Box<dyn std::any::Any + Send>) {
    if let Err(second) = panic::catch_unwind(AssertUnwindSafe(|| drop(payload))) {
        // Custom panic values can panic in Drop. Reclaim ordinary
        // panic messages and bound the cleanup of arbitrary values.
        if second.is::<&'static str>() || second.is::<String>() {
            drop(second);
        } else {
            std::mem::forget(second);
        }
    }
}

fn fresh_id(next: &AtomicU64) -> io::Result<u64> {
    next.try_update(Ordering::Relaxed, Ordering::Relaxed, |value| {
        value.checked_add(1)
    })
    .map_err(|_| io::Error::other("actor identity space exhausted"))
}

struct ActorSystem<M, R: ExitReason> {
    identity: u64,
    #[allow(dead_code, reason = "only programs that ask for the scheduler count read it")]
    schedulers: (usize, usize),
    next_process: AtomicU64,
    #[allow(dead_code, reason = "only programs that make references advance it")]
    next_reference: AtomicU64,
    #[cfg(feature = "actor-aliases")]
    aliases: Arc<Mutex<AliasRegistry<M>>>,
    tasks: Mutex<ActorTasks<M, R>>,
    completed: Notify,
    #[cfg(feature = "actor-application-groups")]
    application_group_changed: Notify,
}

struct ActorTasks<M, R: ExitReason> {
    closing: bool,
    active: BTreeMap<u64, AbortHandle>,
    endpoints: BTreeMap<u64, ProcessRecord<M, R>>,
    names: BTreeMap<&'static str, ActorId>,
    #[cfg(feature = "actor-global")]
    global: GlobalNames,
    monitors: BTreeMap<u64, Monitor<M, R>>,
    application_failure: Option<(&'static str, &'static str, R)>,
    #[cfg(feature = "actor-application-groups")]
    application_groups: BTreeMap<u64, application_group::Group>,
    #[cfg(feature = "actor-timers")]
    timers: ActorTimers<M>,
    #[cfg(feature = "actor-ets")]
    tables: ActorTables,
}

struct ProcessRecord<M, R: ExitReason> {
    endpoint: Pid<M>,
    signals: Arc<ProcessSignals<R>>,
    #[cfg(feature = "actor-group-leader")]
    group_leader: ActorId,
    name: Option<&'static str>,
    watching: BTreeSet<u64>,
    watched_by: BTreeSet<u64>,
    links: BTreeMap<u64, ExitMessage<M, R>>,
    trap_exit: bool,
    applications: Vec<(&'static str, ApplicationMode)>,
    /// The process's dictionary, shared so that another process can read it
    /// (`process_info(Pid, {dictionary, Key})`); its type is the program's
    /// `ActorDictionary`.
    #[allow(dead_code, reason = "only programs that inspect a process read it from here")]
    dictionary: Arc<dyn std::any::Any + Send + Sync>,
    #[cfg(feature = "tcp")]
    tcp: super::socket_runtime::Sockets<super::tcp_runtime::TcpSocket>,
    #[cfg(feature = "udp")]
    udp: super::socket_runtime::Sockets<super::udp_runtime::UdpSocket>,
    #[cfg(feature = "actor-raw-file")]
    raw_files: super::file_handle::RawFileOwner,
}

struct ProcessSignals<R> {
    #[cfg(feature = "actor-client-frames")]
    client_frames: Mutex<Option<gen_server::ClientFrame>>,
    #[cfg(feature = "actor-location")]
    initial: OnceLock<Location>,
    #[cfg(feature = "actor-location")]
    location: Mutex<Activity>,
    #[cfg(feature = "actor-status")]
    status: Arc<process_status::Status>,
    #[cfg(feature = "actor-saved-calls")]
    history: Mutex<CallHistory>,
    received_exit: OnceLock<R>,
    source_exit: OnceLock<R>,
    ready: Notify,
}

type DownMessage<M, R> = fn(ActorReference, ActorId, R) -> M;
type ExitMessage<M, R> = fn(ActorId, R) -> M;

struct Monitor<M, R> {
    reference: ActorReference,
    observer: ActorId,
    subject: ActorId,
    notification: MonitorNotification<M, R>,
    #[allow(dead_code, reason = "only programs that inspect a process read it")]
    kind: MonitorKind,
}

#[allow(dead_code, reason = "each program monitors in only some ways")]
enum MonitorNotification<M, R> {
    Standard(DownMessage<M, R>),
    #[cfg(feature = "actor-aliases")]
    Configured(ConfiguredMonitor<M, R>),
}

impl<M, R> Monitor<M, R> {
    fn post_down(self, endpoint: &Pid<M>, reason: R) {
        match self.notification {
            MonitorNotification::Standard(notify) => {
                endpoint.post_message(notify(self.reference, self.subject, reason));
            }
            #[cfg(feature = "actor-aliases")]
            MonitorNotification::Configured(configured) => {
                configured.post_configured(endpoint, self.reference, Some(self.subject), reason);
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[allow(dead_code, reason = "each program monitors in only some ways")]
enum MonitorKind {
    Process,
    Registered(&'static str),
    Call,
}

impl<M, R: ExitReason> ActorTasks<M, R> {
    fn fail_application(&mut self, failure: &'static str, app: &'static str, reason: R) {
        // Commit the fatal outcome before terminal messages become visible.
        // Waking the root directly also works when it traps ordinary exits.
        if let Some(root) = self.endpoints.get(&ROOT_PROCESS)
            && !self.closing
            && self.application_failure.is_none()
        {
            self.application_failure = Some((failure, app, reason));
            let _ = root.signals.received_exit.set(R::atom(failure));
            root.signals.ready.notify_one();
        }
    }

    fn add_link(&mut self, first: ActorId, second: ActorId, message: ExitMessage<M, R>) {
        for (pid, peer) in [(first, second), (second, first)] {
            self.endpoints
                .get_mut(&pid.process)
                .expect("linked process is running")
                .links
                .insert(peer.process, message);
        }
    }

    fn add_monitor(&mut self, monitor: Monitor<M, R>) {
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

    fn remove_monitor(&mut self, id: u64) -> Option<Monitor<M, R>> {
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

impl<M, R: ExitReason> ProcessRecord<M, R> {
    fn receive_exit(
        &self,
        sender: ActorId,
        reason: R,
        explicit: bool,
        self_exit: bool,
        message: ExitMessage<M, R>,
    ) -> bool {
        if self.signals.received_exit.get().is_some() {
            return false;
        }
        let fatal = if explicit && reason.atom_name() == Some("kill") {
            Some(R::atom("killed"))
        } else if self.trap_exit {
            self.endpoint.post_message(message(sender, reason));
            None
        } else if reason.atom_name() != Some("normal") || self_exit {
            Some(reason)
        } else {
            None
        };
        let terminating = fatal.is_some();
        if let Some(reason) = fatal {
            let _ = self.signals.received_exit.set(reason);
            self.signals.ready.notify_one();
        }
        terminating
    }
}

impl<M, R: ExitReason> ActorSystem<M, R> {
    fn is_alive(&self, pid: ActorId) -> bool {
        self.identity == pid.runtime
            && self
                .tasks
                .lock()
                .unwrap()
                .endpoints
                .contains_key(&pid.process)
    }

    fn begin_shutdown(&self) {
        let mut tasks = self.tasks.lock().unwrap();
        tasks.closing = true;
        for id in tasks.active.keys() {
            let process = &tasks.endpoints[id];
            let _ = process.signals.received_exit.set(R::atom("shutdown"));
            process.signals.ready.notify_one();
        }
    }

    async fn shutdown(&self) -> bool {
        self.begin_shutdown();
        let stopped = tokio::time::timeout(Duration::from_secs(1), async {
            while !self.tasks.lock().unwrap().active.is_empty() {
                self.completed.notified().await;
            }
        })
        .await
        .is_ok();
        if !stopped {
            for child in self.tasks.lock().unwrap().active.values() {
                child.abort();
            }
        }
        #[cfg(feature = "actor-ets")]
        if stopped {
            // Drop rows outside the task lock, once every child has left
            // its final poll. On timeout the system owns them until teardown.
            let tables = {
                let mut tasks = self.tasks.lock().unwrap();
                std::mem::replace(&mut tasks.tables, ActorTables::new())
            };
            drop(tables);
        }
        stopped
    }
}

struct ProcessCompletion<M, R: ExitReason> {
    system: Arc<ActorSystem<M, R>>,
    pid: Option<ActorId>,
    signals: Arc<ProcessSignals<R>>,
    confirm_exit: Option<oneshot::Sender<R>>,
    child: bool,
    panicked: bool,
}

impl<M, R: ExitReason> ProcessCompletion<M, R> {
    // Dropping the completion reads this. rustc misses that for a plain
    // assignment in the task, and warns about it.
    fn record_panic(&mut self) {
        self.panicked = true;
    }

    async fn run<T, F: Future<Output = T>>(&mut self, start: impl FnOnce() -> F) -> Option<T> {
        if self.signals.received_exit.get().is_some() {
            self.panicked = catch_actor_panic(|| drop(start)).is_err();
            return None;
        }
        let future = match catch_actor_panic(start) {
            Ok(future) => future,
            Err(_) => {
                self.panicked = true;
                return None;
            }
        };
        let mut signal = pin!(self.signals.ready.notified());
        #[cfg(feature = "actor-status")]
        let future = process_status::track(&self.signals.status, future);
        #[cfg(feature = "actor-random")]
        let future = crate::random_runtime::per_process(future);
        let mut future = pin!(Some(future));
        let result = poll_fn(|context| {
            if signal.as_mut().poll(context).is_ready() {
                Poll::Ready(Ok(None))
            } else {
                let task = future
                    .as_mut()
                    .as_pin_mut()
                    .expect("actor future is running");
                match catch_actor_panic(|| task.poll(context)) {
                    Ok(poll) => poll.map(|value| Ok(Some(value))),
                    Err(payload) => Poll::Ready(Err(payload)),
                }
            }
        })
        .await;
        // Clearing the pinned option drops the future in place. Tokio must
        // never receive an unwind from the actor's ordinary cleanup.
        if catch_actor_panic(|| future.as_mut().set(None)).is_err() {
            self.panicked = true;
            let _ = catch_actor_panic(|| drop(result));
            return None;
        }
        match result {
            Ok(value) => value,
            Err(_) => {
                self.panicked = true;
                None
            }
        }
    }
}

impl<M, R: ExitReason> Drop for ProcessCompletion<M, R> {
    fn drop(&mut self) {
        self.finish();
    }
}

pub struct Actor<M, R: ExitReason = &'static str, D = ()> {
    system: Arc<ActorSystem<M, R>>,
    endpoint: Pid<M>,
    inbox: AsyncMutex<Inbox<M>>,
    signals: Arc<ProcessSignals<R>>,
    dictionary: Arc<D>,
}

impl<M, R: ExitReason, D: Default> Actor<M, R, D> {
    pub fn scheduler_count(&self, online: bool) -> usize {
        if online {
            self.system.schedulers.1
        } else {
            self.system.schedulers.0
        }
    }

    pub fn local_processes(&self) -> Vec<ActorId> {
        self.system
            .tasks
            .lock()
            .unwrap()
            .endpoints
            .values()
            .map(|process| process.endpoint.id())
            .collect()
    }

    pub fn registered_names(&self) -> Vec<&'static str> {
        self.system
            .tasks
            .lock()
            .unwrap()
            .names
            .keys()
            .copied()
            .collect()
    }

    fn new(system: Arc<ActorSystem<M, R>>) -> io::Result<Self> {
        let process = fresh_id(&system.next_process)?;
        Ok(Self::with_id(system, process))
    }

    fn with_id(system: Arc<ActorSystem<M, R>>, process: u64) -> Self {
        let id = ActorId {
            runtime: system.identity,
            process,
        };
        let (inbox, endpoint) = Inbox::new(
            id,
            #[cfg(feature = "actor-aliases")]
            system.aliases.clone(),
        );
        Self {
            system,
            endpoint,
            inbox: AsyncMutex::new(inbox),
            signals: Arc::new(ProcessSignals {
                #[cfg(feature = "actor-client-frames")]
                client_frames: Mutex::default(),
                #[cfg(feature = "actor-location")]
                initial: OnceLock::new(),
                #[cfg(feature = "actor-location")]
                location: Mutex::default(),
                #[cfg(feature = "actor-status")]
                status: Arc::default(),
                #[cfg(feature = "actor-saved-calls")]
                history: Mutex::default(),
                received_exit: OnceLock::new(),
                source_exit: OnceLock::new(),
                ready: Notify::new(),
            }),
            dictionary: Arc::new(D::default()),
        }
    }

    pub fn own_dictionary(&self) -> &D {
        &self.dictionary
    }

    pub fn pid(&self) -> ActorId {
        self.endpoint.id()
    }

    fn record(&self) -> ProcessRecord<M, R>
    where
        D: Send + Sync + 'static,
    {
        ProcessRecord {
            endpoint: self.endpoint.clone(),
            signals: self.signals.clone(),
            #[cfg(feature = "actor-group-leader")]
            group_leader: ActorId {
                runtime: self.system.identity,
                process: STANDARD_GROUP_LEADER,
            },
            name: None,
            watching: BTreeSet::new(),
            watched_by: BTreeSet::new(),
            links: BTreeMap::new(),
            trap_exit: false,
            applications: Vec::new(),
            dictionary: self.dictionary.clone(),
            #[cfg(feature = "tcp")]
            tcp: Default::default(),
            #[cfg(feature = "udp")]
            udp: Default::default(),
            #[cfg(feature = "actor-raw-file")]
            raw_files: super::file_handle::RawFileOwner::default(),
        }
    }

    #[cfg(feature = "actor-raw-file")]
    pub fn retain_raw_file(&self, file: &super::file_handle::RawFile<ActorId>) {
        let tasks = self.system.tasks.lock().unwrap();
        tasks.endpoints[&self.pid().process].raw_files.retain(file);
    }

    fn completion(&self, child: bool) -> ProcessCompletion<M, R> {
        ProcessCompletion {
            system: self.system.clone(),
            pid: Some(self.pid()),
            signals: self.signals.clone(),
            confirm_exit: None,
            child,
            panicked: false,
        }
    }

    pub fn make_ref(&self) -> io::Result<ActorReference> {
        Ok(ActorReference {
            runtime: self.system.identity,
            value: fresh_id(&self.system.next_reference)?.checked_mul(2)
                .ok_or_else(|| io::Error::other("actor reference space exhausted"))?,
        })
    }

    #[cfg(feature = "actor-group-leader")]
    pub fn group_leader(&self) -> ActorId {
        self.process_group_leader(self.pid())
            .expect("a running process has a group leader")
    }

    #[cfg(feature = "actor-kernel-group-leader")]
    pub fn kernel_group_leader(&self) -> ActorId {
        ActorId {
            runtime: self.system.identity,
            process: KERNEL_GROUP_LEADER,
        }
    }

    #[cfg(feature = "actor-group-leader")]
    pub fn process_group_leader(&self, pid: ActorId) -> Option<ActorId> {
        if pid.runtime != self.system.identity {
            return None;
        }
        let tasks = self.system.tasks.lock().unwrap();
        tasks
            .endpoints
            .get(&pid.process)
            .map(|record| record.group_leader)
    }

    #[cfg(feature = "actor-group-leader")]
    pub fn is_standard_io(&self, pid: ActorId) -> bool {
        let leaders = [
            STANDARD_GROUP_LEADER,
            #[cfg(feature = "actor-kernel-group-leader")]
            KERNEL_GROUP_LEADER,
        ];
        pid.runtime == self.system.identity && leaders.contains(&pid.process)
    }

    #[cfg(feature = "actor-group-leader")]
    pub fn set_group_leader(&self, target: ActorId, leader: ActorId) -> bool {
        if target.runtime != self.system.identity || leader.runtime != self.system.identity {
            return false;
        }
        let mut tasks = self.system.tasks.lock().unwrap();
        #[cfg(feature = "actor-application-groups")]
        if tasks
            .application_groups
            .get(&leader.process)
            .is_some_and(application_group::Group::is_closing)
        {
            return false;
        }
        let Some(record) = tasks.endpoints.get_mut(&target.process) else {
            return false;
        };
        #[cfg(feature = "actor-application-groups")]
        let previous = record.group_leader;
        record.group_leader = leader;
        #[cfg(feature = "actor-application-groups")]
        if previous != leader && tasks.application_groups.contains_key(&previous.process) {
            self.system.application_group_changed.notify_waiters();
        }
        true
    }

    pub fn is_alive(&self, pid: ActorId) -> bool {
        self.system.is_alive(pid)
    }

    pub fn process_liveness(&self) -> impl Fn(ActorId) -> bool + Send + 'static
    where
        M: Send + 'static,
    {
        let system = Arc::clone(&self.system);
        move |pid| system.is_alive(pid)
    }

    pub fn mark_exit(&self, reason: R) {
        let _ = self.signals.source_exit.set(reason);
    }

    pub(super) fn track_application_root(
        &self,
        pid: ActorId,
        app: &'static str,
        mode: ApplicationMode,
    ) -> bool {
        if pid.runtime != self.system.identity {
            return false;
        }
        let mut tasks = self.system.tasks.lock().unwrap();
        let Some(record) = tasks.endpoints.get_mut(&pid.process) else {
            return false;
        };
        record.applications.push((app, mode));
        true
    }

    pub(super) fn untrack_application_root(&self, pid: ActorId, app: &'static str) {
        let mut tasks = self.system.tasks.lock().unwrap();
        if pid.runtime == self.system.identity
            && let Some(record) = tasks.endpoints.get_mut(&pid.process)
        {
            record.applications.retain(|(name, _)| *name != app);
        }
    }

    pub(super) fn report_application_failure(&self, failure: &'static str, app: &'static str, reason: R) {
        self.system
            .tasks
            .lock()
            .unwrap()
            .fail_application(failure, app, reason);
    }

    pub fn link(&self, pid: ActorId, message: ExitMessage<M, R>) -> bool {
        let mut tasks = self.system.tasks.lock().unwrap();
        if pid == self.pid() {
            return true;
        }
        if pid.runtime == self.system.identity && tasks.endpoints.contains_key(&pid.process) {
            tasks.add_link(self.pid(), pid, message);
            return true;
        }
        let actor = &tasks.endpoints[&self.pid().process];
        if actor.trap_exit {
            actor.receive_exit(pid, R::atom("noproc"), false, false, message);
        }
        actor.trap_exit
    }

    pub fn unlink(&self, pid: ActorId) {
        if pid.runtime == self.system.identity {
            let mut tasks = self.system.tasks.lock().unwrap();
            for (pid, peer) in [(self.pid(), pid), (pid, self.pid())] {
                if let Some(record) = tasks.endpoints.get_mut(&pid.process) {
                    record.links.remove(&peer.process);
                }
            }
        }
    }

    pub fn set_trap_exit(&self, enabled: bool) -> bool {
        let mut tasks = self.system.tasks.lock().unwrap();
        let actor = tasks
            .endpoints
            .get_mut(&self.pid().process)
            .expect("process that sets its flag is running");
        std::mem::replace(&mut actor.trap_exit, enabled)
    }

    pub async fn exit_signal(&self, pid: ActorId, reason: R, message: ExitMessage<M, R>) {
        let self_exit = pid == self.pid();
        let fatal = {
            let tasks = self.system.tasks.lock().unwrap();
            pid.runtime == self.system.identity
                && tasks.endpoints.get(&pid.process).is_some_and(|record| {
                    record.receive_exit(self.pid(), reason, true, self_exit, message)
                })
        };
        if self_exit && fatal {
            std::future::pending::<()>().await;
        }
    }

    pub fn monitor(&self, pid: ActorId, message: DownMessage<M, R>) -> io::Result<ActorReference> {
        // A self monitor allocates an identity but cannot deliver DOWN.
        if pid == self.pid() {
            return self.make_ref();
        }
        self.monitor_and_send(pid, message, MonitorKind::Process, |_| None)
            .map(|reference| reference.expect("plain monitor always returns its reference"))
    }

    pub(super) fn monitor_call(
        &self,
        pid: ActorId,
        message: DownMessage<M, R>,
        request: impl FnOnce(ActorId, ActorReference) -> M,
    ) -> io::Result<Option<ActorReference>> {
        self.monitor_and_send(pid, message, MonitorKind::Call, |reference| Some(request(self.pid(), reference)))
    }

    fn monitor_and_send(
        &self,
        pid: ActorId,
        message: DownMessage<M, R>,
        kind: MonitorKind,
        request: impl FnOnce(ActorReference) -> Option<M>,
    ) -> io::Result<Option<ActorReference>> {
        let mut reference = self.make_ref()?;
        // Preserve the distinction between a revocable call alias and an ordinary
        // reply tag even after a timeout removes the monitor. The low bit
        // travels with the identity through tuples, messages and ETS.
        if kind == MonitorKind::Call { reference.value |= 1; }
        // Construct outside the lock. Once a call monitor is observable
        // through process_info, the corresponding request must already be
        // in the server mailbox or have been consumed by the server.
        let request = request(reference);
        let mut tasks = self.system.tasks.lock().unwrap();
        if pid.runtime == self.system.identity && tasks.endpoints.contains_key(&pid.process) {
            tasks.add_monitor(Monitor {
                reference,
                observer: self.pid(),
                subject: pid,
                notification: MonitorNotification::Standard(message),
                kind,
            });
            if let Some(request) = request {
                tasks.endpoints[&pid.process].endpoint.post_message(request);
            }
        } else if request.is_some() {
            // No request was delivered. A stop requesting :noproc must
            // distinguish this from a server actually exiting :noproc.
            return Ok(None);
        } else {
            self.endpoint
                .post_message(message(reference, pid, R::atom("noproc")));
        }
        Ok(Some(reference))
    }

    pub fn demonitor(&self, reference: ActorReference) -> bool {
        if reference.runtime != self.system.identity {
            return false;
        }
        #[cfg(feature = "actor-aliases")]
        self.retire_reply_monitors(self.endpoint.admit_pending());
        let mut tasks = self.system.tasks.lock().unwrap();
        if tasks
            .monitors
            .get(&reference.value)
            .is_some_and(|monitor| monitor.observer == self.pid())
        {
            let monitor = tasks
                .remove_monitor(reference.value)
                .expect("owned monitor");
            #[cfg(feature = "actor-aliases")]
            if let MonitorNotification::Configured(configured) = monitor.notification {
                configured
                    .delivery
                    .cancel(&mut self.system.aliases.lock().unwrap());
            }
            #[cfg(not(feature = "actor-aliases"))]
            drop(monitor);
            true
        } else {
            #[cfg(feature = "actor-aliases")]
            {
                drop(tasks);
                NonZeroU64::new(reference.value).is_some_and(|id| {
                    self.system
                        .aliases
                        .lock()
                        .unwrap()
                        .demonitor_controller(id, self.pid())
                })
            }
            #[cfg(not(feature = "actor-aliases"))]
            false
        }
    }

    pub fn flush_monitor(&self, predicate: impl FnMut(&M) -> bool) {
        #[cfg(feature = "actor-aliases")]
        self.retire_reply_monitors(self.endpoint.remove_first(predicate));
        #[cfg(not(feature = "actor-aliases"))]
        self.endpoint.remove_first(predicate);
    }

    // A GenServer reply and the monitor's terminal message share the same
    // registry lock. Whichever wins removes the monitor, so a stale or
    // duplicate reply cannot reach a caller that already stopped waiting.
    pub(super) fn post_call_reply(&self, caller: ActorId, reference: ActorReference, reply: M) {
        if reference.runtime != self.system.identity {
            return;
        }
        if reference.value & 1 == 0 {
            self.post(caller, reply);
            return;
        }
        let mut tasks = self.system.tasks.lock().unwrap();
        if tasks
            .monitors
            .get(&reference.value)
            .is_some_and(|monitor| monitor.observer == caller && monitor.kind == MonitorKind::Call)
        {
            tasks.remove_monitor(reference.value);
            tasks.endpoints[&caller.process].endpoint.post_message(reply);
        }
    }

    pub fn register(&self, pid: ActorId, name: &'static str) -> Result<(), RegisterError> {
        if matches!(name, "undefined" | "nil" | "true" | "false") {
            return Err(RegisterError::Reserved);
        }
        self.register_actor(pid, name)
    }

    pub fn register_bif(&self, pid: ActorId, name: &'static str) -> Result<(), RegisterError> {
        if name == "undefined" {
            return Err(RegisterError::Reserved);
        }
        self.register_actor(pid, name)
    }

    pub(super) fn register_server(&self, name: &'static str) -> Result<(), RegisterError> {
        self.register_actor(self.pid(), name)
    }

    fn register_actor(&self, pid: ActorId, name: &'static str) -> Result<(), RegisterError> {
        if pid.runtime != self.system.identity {
            return Err(RegisterError::Unavailable);
        }
        let mut tasks = self.system.tasks.lock().unwrap();
        let process = tasks
            .endpoints
            .get(&pid.process)
            .ok_or(RegisterError::Unavailable)?;
        if process.name.is_some() {
            return Err(RegisterError::AlreadyNamed);
        }
        if let Some(&owner) = tasks.names.get(name) {
            return Err(RegisterError::Taken(owner));
        }
        tasks
            .endpoints
            .get_mut(&pid.process)
            .expect("registered process record")
            .name = Some(name);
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
            endpoint.post_message(value);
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
        let mut inbox = self.inbox.lock().await;
        #[cfg(feature = "actor-aliases")]
        return inbox
            .receive_following_signals(deadline, select, |references| {
                self.retire_reply_monitors(references)
            })
            .await;
        #[cfg(not(feature = "actor-aliases"))]
        inbox.receive(deadline, select).await
    }
}

impl<M, R: ExitReason> ProcessCompletion<M, R> {
    fn finish(&mut self) -> Option<R> {
        let pid = self.pid.take()?;
        #[cfg(feature = "actor-aliases")]
        self.system.aliases.lock().unwrap().remove_owner(pid);
        let mut tasks = self.system.tasks.lock().unwrap();
        let process = tasks
            .endpoints
            .remove(&pid.process)
            .expect("running process");
        #[cfg(feature = "actor-timers")]
        let canceled_timers = tasks.timers.remove_process(pid);
        #[cfg(feature = "actor-ets")]
        // Cancellation is observed at a poll boundary. During global
        // shutdown another worker may still be inside a registry lookup.
        // Ordinary exits must still release tables before notifying monitors.
        let removed_tables = (!tasks.closing).then(|| tasks.tables.remove_owner(pid.process));
        #[cfg(feature = "tcp")]
        drop(process.tcp);
        #[cfg(feature = "udp")]
        drop(process.udp);
        #[cfg(feature = "actor-raw-file")]
        process.raw_files.close_all();
        if let Some(name) = process.name {
            tasks.names.remove(name);
        }
        #[cfg(feature = "actor-global")]
        tasks.global.release(pid);
        #[cfg(feature = "actor-application-groups")]
        if tasks.departed_application_group(pid, process.group_leader) {
            self.system.application_group_changed.notify_waiters();
        }
        for id in process.watching {
            tasks.remove_monitor(id);
        }
        let received = self.signals.received_exit.get().cloned();
        let terminal_panic = received.is_none() && self.panicked;
        let reason = received
            .clone()
            .or_else(|| terminal_panic.then(|| R::atom("exnative_panic")))
            .or_else(|| self.signals.source_exit.get().cloned())
            .unwrap_or_else(|| R::atom(if tasks.closing { "shutdown" } else { "normal" }));
        if let Some((app, _)) = process
            .applications
            .into_iter()
            .find(|(_, mode)| mode.stops_runtime(&reason))
        {
            tasks.fail_application("application_terminated", app, reason.clone());
        }
        for (peer, message) in process.links {
            if let Some(record) = tasks.endpoints.get_mut(&peer) {
                record.links.remove(&pid.process);
                record.receive_exit(pid, reason.clone(), false, false, message);
            }
        }
        for id in process.watched_by {
            if let Some(monitor) = tasks.remove_monitor(id)
                && let Some(observer) = tasks.endpoints.get(&monitor.observer.process)
            {
                // A demonitor that follows this registry update can flush the
                // notification that has just been posted.
                monitor.post_down(&observer.endpoint, reason.clone());
            }
        }
        if self.child {
            tasks.active.remove(&pid.process);
            self.system.completed.notify_one();
        }
        drop(tasks);
        #[cfg(feature = "actor-timers")]
        drop(canceled_timers);
        #[cfg(feature = "actor-ets")]
        drop(removed_tables);
        if self.child && self.panicked {
            let status = if terminal_panic {
                "panicked"
            } else {
                "panicked while stopping"
            };
            let _ = writeln!(io::stderr().lock(), "actor {pid} {status}");
        }
        if let Some(confirm_exit) = self.confirm_exit.take() {
            let _ = confirm_exit.send(reason);
        }
        received
    }
}

impl<M: Send + 'static, R: ExitReason, D: Default + Send + Sync + 'static> Actor<M, R, D> {
    pub fn spawn<F, T>(
        &self,
        #[cfg(feature = "actor-location")] initial: Option<Location>,
        entry: impl FnOnce(Actor<M, R, D>) -> F + Send + 'static,
    ) -> io::Result<ActorId>
    where
        F: Future<Output = T> + Send,
    {
        self.spawn_task(#[cfg(feature = "actor-location")] initial, entry, SpawnMode::Unlinked, None)
    }

    pub fn spawn_monitor<F, T>(
        &self,
        #[cfg(feature = "actor-location")] initial: Option<Location>,
        entry: impl FnOnce(Actor<M, R, D>) -> F + Send + 'static,
        message: DownMessage<M, R>,
    ) -> io::Result<(ActorId, ActorReference)>
    where
        F: Future<Output = T> + Send,
    {
        let reference = self.make_ref()?;
        let pid = self.spawn_task(#[cfg(feature = "actor-location")] initial, entry, SpawnMode::Monitored(reference, message), None)?;
        Ok((pid, reference))
    }

    pub fn spawn_link<F, T>(
        &self,
        #[cfg(feature = "actor-location")] initial: Option<Location>,
        entry: impl FnOnce(Actor<M, R, D>) -> F + Send + 'static,
        message: ExitMessage<M, R>,
    ) -> io::Result<ActorId>
    where
        F: Future<Output = T> + Send,
    {
        self.spawn_task(#[cfg(feature = "actor-location")] initial, entry, SpawnMode::Linked(message), None)
    }

    /// A module loader has its own mailbox, dictionary and process lifetime.
    /// Wait for cleanup as well as its result before loading another module.
    pub async fn run_load_hook<F, T, E>(
        &self,
        entry: impl FnOnce(Actor<M, R, D>) -> F + Send + 'static,
    ) -> io::Result<Result<T, E>>
    where
        F: Future<Output = Result<T, E>> + Send,
        T: Send + 'static,
        E: Send + 'static,
    {
        let (deliver, result) = oneshot::channel();
        let (_, finished) = self.spawn_confirmed(
            move |child| async move {
                let signals = Arc::clone(&child.signals);
                let value = entry(child).await;
                // A successful loader exits with :ok. Linked processes
                // must observe that reason instead of a normal return.
                let reason = if value.is_ok() { "ok" } else { "error" };
                let _ = signals.source_exit.set(R::atom(reason));
                let _ = deliver.send(value);
            },
            None,
        )?;
        let reason = finished.await.map_err(|_| io::Error::other("module loader lost"))?;
        if !matches!(reason.atom_name(), Some("ok" | "error")) {
            return Err(io::Error::other(format!("module loader exited: {}", reason.diagnostic())));
        }
        result.await.map_err(|_| io::Error::other("module loader returned no result"))
    }

    pub(super) fn spawn_confirmed<F, T>(
        &self,
        entry: impl FnOnce(Actor<M, R, D>) -> F + Send + 'static,
        link: Option<ExitMessage<M, R>>,
    ) -> io::Result<(ActorId, oneshot::Receiver<R>)>
    where
        F: Future<Output = T> + Send,
    {
        let (confirm_exit, finished) = oneshot::channel();
        let mode = link.map_or(SpawnMode::Unlinked, SpawnMode::Linked);
        let pid = self.spawn_task(#[cfg(feature = "actor-location")] None, entry, mode, Some(confirm_exit))?;
        Ok((pid, finished))
    }

    fn spawn_task<F, T>(
        &self,
        #[cfg(feature = "actor-location")] initial: Option<Location>,
        entry: impl FnOnce(Actor<M, R, D>) -> F + Send + 'static,
        mode: SpawnMode<M, R>,
        confirm_exit: Option<oneshot::Sender<R>>,
    ) -> io::Result<ActorId>
    where
        F: Future<Output = T> + Send,
    {
        let child = Self::new(self.system.clone())?;
        #[cfg(feature = "actor-location")]
        if let Some(entry) = initial {
            child.signals.initial.set(entry).unwrap();
        }
        let pid = child.pid();
        let (start, ready) = oneshot::channel();
        let mut tasks = self.system.tasks.lock().unwrap();
        if tasks.closing {
            return Err(io::Error::other("actor runtime is shutting down"));
        }
        let mut completion = child.completion(true);
        completion.confirm_exit = confirm_exit;
        let record = child.record();
        #[cfg(feature = "actor-group-leader")]
        let record = ProcessRecord {
            group_leader: tasks.endpoints[&self.pid().process].group_leader,
            ..record
        };
        tasks.endpoints.insert(pid.process, record);
        let (link, monitor) = match mode {
            SpawnMode::Unlinked => (None, None),
            SpawnMode::Linked(message) => (Some(message), None),
            SpawnMode::Monitored(reference, message) => (
                None,
                Some((reference, MonitorNotification::Standard(message))),
            ),
            #[cfg(feature = "actor-aliases")]
            SpawnMode::Configured { link, monitor } => (link, monitor),
        };
        if let Some(message) = link {
            tasks.add_link(self.pid(), pid, message);
        }
        if let Some((reference, notification)) = monitor {
            tasks.add_monitor(Monitor {
                reference,
                observer: self.pid(),
                subject: pid,
                notification,
                kind: MonitorKind::Process,
            });
        }
        let task = tokio::spawn(async move {
            if ready.await.is_ok() {
                let result = completion.run(|| entry(child)).await;
                if catch_actor_panic(|| drop(result)).is_err() {
                    completion.record_panic();
                }
            }
        });
        tasks.active.insert(pid.process, task.abort_handle());
        drop(tasks);
        let _ = start.send(());
        Ok(pid)
    }
}

#[allow(dead_code, reason = "each program spawns in only some ways")]
enum SpawnMode<M, R> {
    Unlinked,
    Linked(ExitMessage<M, R>),
    Monitored(ActorReference, DownMessage<M, R>),
    #[cfg(feature = "actor-aliases")]
    Configured {
        link: Option<ExitMessage<M, R>>,
        monitor: Option<(ActorReference, MonitorNotification<M, R>)>,
    },
}

pub async fn wait_milliseconds(milliseconds: Option<u64>) {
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
        let prefix = if formatter.alternate() { "" } else { "#PID" };
        write!(formatter, "{prefix}<0.{}.0>", self.process)
    }
}

#[allow(dead_code, reason = "only some programs can register a reserved name")]
pub enum RegisterError {
    AlreadyNamed,
    Reserved,
    Unavailable,
    Taken(ActorId),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ActorReference {
    runtime: u64,
    value: u64,
}

impl std::fmt::Display for ActorReference {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let prefix = if formatter.alternate() {
            "#Ref"
        } else {
            "#Reference"
        };
        write!(formatter, "{prefix}<0.0.{}.{}>", self.runtime, self.value)
    }
}

impl ActorReference {
    #[cfg(feature = "actor-ets")]
    pub fn from_identity([runtime, value]: [u64; 2]) -> Self {
        Self { runtime, value }
    }

    pub fn reference_identity(self) -> [u64; 2] {
        [self.runtime, self.value]
    }
}

pub struct Pid<M> {
    id: ActorId,
    mailbox: Weak<Mailbox<M>>,
}

struct Mailbox<M> {
    ready: Notify,
    queue: Mutex<Option<MailboxQueue<M>>>,
    #[cfg(feature = "actor-aliases")]
    aliases: Arc<Mutex<AliasRegistry<M>>>,
}

#[cfg(not(feature = "actor-aliases"))]
type MailboxQueue<M> = VecDeque<Message<M>>;
#[cfg(feature = "actor-aliases")]
type MailboxQueue<M> = AliasMailbox<M>;

struct Message<M> {
    accepted: Instant,
    value: M,
    #[cfg(feature = "actor-aliases")]
    alias: Option<NonZeroU64>,
    #[cfg(feature = "actor-aliases")]
    priority: bool,
    #[cfg(feature = "actor-aliases")]
    monitor: Option<MonitorDelivery>,
}

impl<M> Message<M> {
    fn ordinary(accepted: Instant, value: M) -> Self {
        Self {
            accepted,
            value,
            #[cfg(feature = "actor-aliases")]
            alias: None,
            #[cfg(feature = "actor-aliases")]
            priority: false,
            #[cfg(feature = "actor-aliases")]
            monitor: None,
        }
    }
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

    pub fn post_message(&self, value: M) {
        self.enqueue(|accepted| Message::ordinary(accepted, value));
    }

    fn enqueue(&self, message: impl FnOnce(Instant) -> Message<M>) {
        if let Some(mailbox) = self.mailbox.upgrade() {
            let mut queue = mailbox.queue.lock().unwrap();
            if let Some(queue) = queue.as_mut() {
                queue.push_back(message(Instant::now()));
                mailbox.ready.notify_one();
            }
        }
    }

    #[cfg(not(feature = "actor-aliases"))]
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
    fn new(
        id: ActorId,
        #[cfg(feature = "actor-aliases")] aliases: Arc<Mutex<AliasRegistry<M>>>,
    ) -> (Self, Pid<M>) {
        let mailbox = Arc::new(Mailbox {
            ready: Notify::new(),
            queue: Mutex::new(Some(MailboxQueue::default())),
            #[cfg(feature = "actor-aliases")]
            aliases,
        });
        let pid = Pid {
            id,
            mailbox: Arc::downgrade(&mailbox),
        };
        (Self { mailbox }, pid)
    }

    #[cfg(not(feature = "actor-aliases"))]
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
