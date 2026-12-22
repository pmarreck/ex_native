use std::future::Future;
use std::pin::pin;
use std::sync::MutexGuard;
use std::task::{Context, Waker};

use tokio::task::AbortHandle;
use tokio::task::coop::consume_budget;

/// Sends the owner of a socket a message about an event.
pub type Owner<S, E> = Box<dyn Fn(&S, E) + Send>;

/// What an active socket needs besides its options. The lock on it is held for
/// as long as it takes to read once and send what that finds, so a change of
/// the options comes before or after it. No other lock of a socket is held
/// when this one is taken, nor is a lock of the actor system taken under it.
pub struct Delivery<S, E> {
    owner: Option<Owner<S, E>>,
    /// The task that waits for more to send. It runs only while the socket is
    /// active and open.
    task: Option<AbortHandle>,
    /// How many tasks there have been, which is the number of the last one.
    tasks: u64,
    /// Whether the owner knows that the connection ended.
    pub told_end: bool,
}

impl<S, E> Default for Delivery<S, E> {
    fn default() -> Self {
        Self {
            owner: None,
            task: None,
            tasks: 0,
            told_end: false,
        }
    }
}

impl<S, E> Delivery<S, E> {
    pub fn send(&self, socket: &S, event: E) {
        if let Some(owner) = &self.owner {
            owner(socket, event);
        }
    }

    pub fn is_waiting(&self) -> bool {
        self.task.is_some()
    }

    /// Starts a task, which gets its number.
    pub fn wait<F: Future<Output = ()> + Send + 'static>(&mut self, task: impl FnOnce(u64) -> F) {
        self.tasks += 1;
        self.task = Some(tokio::spawn(task(self.tasks)).abort_handle());
    }

    /// Whether the task with this number is to go on. One that was stopped may
    /// still run once more on another thread. It must not wait for the system
    /// then, which wakes only the last task that did, and not its successor.
    pub fn is_current(&self, number: u64) -> bool {
        self.task.is_some() && self.tasks == number
    }

    /// Ends the task, which may be the one that calls this.
    pub fn stop(&mut self) {
        if let Some(task) = self.task.take() {
            task.abort();
        }
    }

    /// For a socket that closes and has nothing more to tell.
    pub fn close(&mut self) {
        self.stop();
        self.owner = None;
    }
}

/// A socket that can send what it receives to its owner.
pub trait ActiveSocket: OwnedSocket + 'static {
    type Event: 'static;
    /// The event of a count of messages that reached zero.
    const PASSIVE: Self::Event;

    fn delivery(&self) -> &Mutex<Delivery<Self, Self::Event>>;

    /// Delivers for an active socket whose options were `before`.
    fn start(
        &self,
        delivery: &mut Delivery<Self, Self::Event>,
        options: SocketOptions,
        before: SocketOptions,
    );

    /// Does what the options ask for since they were `before`.
    fn settle(&self, delivery: &mut Delivery<Self, Self::Event>, before: SocketOptions) {
        let options = self.with_options(|options, _| {
            let found = *options;
            options.spent = 0;
            options.was_activated = false;
            found
        });
        for _ in 0..options.spent {
            delivery.send(self, Self::PASSIVE);
        }
        if options.is_active() {
            self.start(delivery, options, before);
        } else {
            delivery.stop();
        }
    }

    /// Changes the options between two messages.
    fn change_active<T>(
        &self,
        operation: impl FnOnce(&mut SocketOptions, Option<&SockRef<'_>>) -> T,
    ) -> T {
        let mut delivery = lock(self.delivery());
        let (before, result) =
            self.with_options(|options, system| (*options, operation(options, system)));
        self.settle(&mut delivery, before);
        result
    }

    /// Gives a new socket its owner, which gets a message from here on for
    /// whatever the options say.
    fn own(&self, owner: Owner<Self, Self::Event>) {
        let mut delivery = lock(self.delivery());
        delivery.owner = Some(owner);
        let before = self.with_options(|options, _| SocketOptions {
            active: Active::Passive,
            ..*options
        });
        self.settle(&mut delivery, before);
    }

    /// Makes the socket passive, and returns what it was.
    fn pause(&self) -> Active {
        let mut delivery = lock(self.delivery());
        delivery.stop();
        self.with_options(|options, _| std::mem::replace(&mut options.active, Active::Passive))
    }

    /// Gives a paused socket to another owner and makes it what it was.
    fn resume(&self, active: Active, owner: Owner<Self, Self::Event>) {
        let mut delivery = lock(self.delivery());
        delivery.owner = Some(owner);
        let before = self.with_options(|options, _| {
            let before = *options;
            if active != Active::Passive {
                options.set_active(active);
            }
            before
        });
        self.settle(&mut delivery, before);
    }
}

/// Whether the process may go on before others get their turn. A program can
/// make a socket active again and again without ever waiting.
pub fn has_turn() -> bool {
    let mut context = Context::from_waker(Waker::noop());
    pin!(consume_budget()).poll(&mut context).is_ready()
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}
