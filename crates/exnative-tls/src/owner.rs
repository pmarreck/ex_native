//! A process owns a socket. Copies in messages carry access but no ownership.
//! Closing and process exit both interrupt readers and start a bounded drain.
use super::TlsStream;
use std::future::poll_fn;
use std::io::{self, ErrorKind};
use std::pin::pin;
use std::sync::Arc;
use std::task::Poll;
use std::time::Duration;
use tokio::runtime::Handle;
use tokio::sync::{OwnedSemaphorePermit, RwLock, RwLockReadGuard, Semaphore, watch};

pub(super) const DEFAULT_GRACE: Duration = Duration::from_secs(5);

/// Reserve capacity before the handshake. Keep the permit through shutdown
/// so even a burst of immediate closes cannot create unlimited drain tasks.
pub struct SocketPool {
    slots: Arc<Semaphore>,
    capacity: u32,
    grace: Duration,
}

impl SocketPool {
    pub fn new(capacity: u32) -> io::Result<Self> {
        if capacity == 0 || capacity as usize > Semaphore::MAX_PERMITS {
            return Err(ErrorKind::InvalidInput.into());
        }
        Ok(Self {
            slots: Arc::new(Semaphore::new(capacity as usize)),
            capacity,
            grace: DEFAULT_GRACE,
        })
    }

    /// Bound each phase independently with the same allowance. An existing
    /// send gets this long, followed by at most this long to drain TCP.
    pub fn with_close_grace(mut self, grace: Duration) -> Self {
        self.grace = grace;
        self
    }

    pub fn reserve(&self) -> Option<Reservation> {
        let permit = self.slots.clone().try_acquire_owned().ok()?;
        Some(Reservation {
            permit,
            grace: self.grace,
        })
    }

    /// Once the program has released its owners, wait for outstanding
    /// closes. The runtime's exit deadline applies around this future.
    pub async fn finish(&self) {
        let _all = self
            .slots
            .acquire_many(self.capacity)
            .await
            .expect("pool never closed");
    }
}

pub struct Reservation {
    permit: OwnedSemaphorePermit,
    grace: Duration,
}

impl Reservation {
    pub fn attach(self, stream: TlsStream) -> io::Result<SocketOwner> {
        let runtime = Handle::try_current().map_err(io::Error::other)?;
        let (closed, _) = watch::channel(false);
        Ok(SocketOwner(Socket(Arc::new(Shared {
            runtime,
            closed,
            live: RwLock::new(Some((stream, self.permit))),
            grace: self.grace,
        }))))
    }
}

/// Move this token on a controlling process transfer. Dropping a copy of
/// the socket itself must not close a socket that still has an owner.
pub struct SocketOwner(Socket);

impl SocketOwner {
    pub fn socket(&self) -> Socket {
        self.0.clone()
    }
}

impl Drop for SocketOwner {
    fn drop(&mut self) {
        self.0.close();
    }
}

type Live = Option<(TlsStream, OwnedSemaphorePermit)>;

struct Shared {
    runtime: Handle,
    closed: watch::Sender<bool>,
    live: RwLock<Live>,
    grace: Duration,
}

#[derive(Clone)]
pub struct Socket(Arc<Shared>);

impl PartialEq for Socket {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for Socket {}

impl Socket {
    pub fn is_closed(&self) -> bool {
        *self.0.closed.borrow()
    }

    pub fn close(&self) {
        if self.0.closed.send_replace(true) {
            return;
        }
        let shared = Arc::clone(&self.0);
        self.0.runtime.spawn(async move {
            let live = shared.live.write().await.take();
            if let Some((stream, _permit)) = live {
                // No drain result can undo the local close. The permit
                // is released on completion, deadline, or runtime shutdown.
                let _ = stream.close_with_limit(shared.grace).await;
            }
        });
    }

    // A pending drain has priority over new readers. Race the lock against
    // shutdown so calls cannot queue behind a send that is still finishing.
    async fn open(
        &self,
        shutdown: &mut watch::Receiver<bool>,
    ) -> Option<RwLockReadGuard<'_, Live>> {
        if self.is_closed() {
            return None;
        }
        let mut closing = pin!(shutdown.changed());
        let mut acquire = pin!(self.0.live.read());
        poll_fn(|cx| {
            if closing.as_mut().poll(cx).is_ready() {
                Poll::Ready(None)
            } else {
                acquire
                    .as_mut()
                    .poll(cx)
                    .map(|guard| (!self.is_closed()).then_some(guard))
            }
        })
        .await
    }

    pub async fn recv(&self, length: usize) -> io::Result<Option<Vec<u8>>> {
        let mut shutdown = self.0.closed.subscribe();
        let live = self.open(&mut shutdown).await;
        let Some((stream, _)) = live.as_deref().and_then(Option::as_ref) else {
            return Ok(None);
        };
        let mut read = pin!(stream.recv(length));
        let mut closing = pin!(shutdown.changed());
        let result = poll_fn(|cx| {
            if closing.as_mut().poll(cx).is_ready() {
                Poll::Ready(Ok(None))
            } else {
                read.as_mut().poll(cx)
            }
        })
        .await;
        // Retire the permit on peer EOF even if the owner remains alive.
        // A rejected length is a local argument error, not a disconnection.
        match &result {
            Ok(Some(_)) => {}
            Err(err) if err.kind() == ErrorKind::InvalidInput => {}
            _ => self.close(),
        }
        result
    }

    pub async fn send(&self, bytes: &[u8]) -> io::Result<()> {
        let mut shutdown = self.0.closed.subscribe();
        let live = self.open(&mut shutdown).await;
        let Some((stream, _)) = live.as_deref().and_then(Option::as_ref) else {
            return Err(ErrorKind::BrokenPipe.into());
        };
        let mut send = pin!(stream.send(bytes));
        let mut closing = pin!(shutdown.changed());
        let result = poll_fn(|cx| {
            if closing.as_mut().poll(cx).is_ready() {
                Poll::Ready(None)
            } else {
                send.as_mut().poll(cx).map(Some)
            }
        })
        .await;
        match result {
            Some(done) => done,
            // A response already in flight gets a bounded opportunity to
            // finish. A peer that never reads cannot retain a slot forever.
            None => tokio::time::timeout(self.0.grace, send)
                .await
                .map_err(|_| io::Error::from(ErrorKind::TimedOut))?,
        }
    }
}
