use std::collections::VecDeque;
use std::future::Future;
use std::sync::{Arc, Mutex, Weak};

use tokio::sync::Notify;
use tokio::time::{Instant, timeout_at};

pub fn run_root<T>(entry: impl Future<Output = T>) -> std::io::Result<T> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_time()
        .build()?;
    Ok(runtime.block_on(entry))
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

impl<M> Pid<M> {
    pub fn id(&self) -> ActorId {
        self.id
    }

    pub fn send(&self, value: M) -> M
    where
        M: Clone,
    {
        if let Some(mailbox) = self.mailbox.upgrade() {
            let mut queue = mailbox.queue.lock().unwrap();
            if let Some(queue) = queue.as_mut() {
                queue.push_back(Message {
                    accepted: Instant::now(),
                    value: value.clone(),
                });
                mailbox.ready.notify_one();
            }
        }
        value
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
