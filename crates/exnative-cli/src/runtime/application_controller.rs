use std::collections::VecDeque;
use std::io;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;
use tokio::sync::oneshot;
use tokio::time::Instant;

enum Request {
    Update(Box<dyn FnOnce() + Send>),
    SetSuspended(bool, oneshot::Sender<()>),
}

struct State {
    pending: VecDeque<Request>,
    suspended: bool,
    serving: bool,
}

pub struct Controller {
    state: Mutex<State>,
}

impl Controller {
    pub const fn new() -> Self {
        Self {
            state: Mutex::new(State {
                pending: VecDeque::new(),
                suspended: false,
                serving: false,
            }),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn submit(&'static self, request: Request) {
        let activate = {
            let mut state = self.state();
            let can_run = !state.suspended || matches!(request, Request::SetSuspended(..));
            state.pending.push_back(request);
            let activate = can_run && !state.serving;
            state.serving |= activate;
            activate
        };
        if activate {
            tokio::spawn(self.serve());
        }
    }

    fn next(&self) -> Option<Request> {
        let mut state = self.state();
        let next = if state.suspended {
            // System requests can resume a suspended controller without
            // removing any of the ordinary requests ahead of them.
            let control = state
                .pending
                .iter()
                .position(|request| matches!(request, Request::SetSuspended(..)));
            control.and_then(|index| state.pending.remove(index))
        } else {
            state.pending.pop_front()
        };
        if next.is_none() {
            state.serving = false;
        }
        next
    }

    async fn serve(&'static self) {
        while let Some(request) = self.next() {
            match request {
                Request::Update(update) => update(),
                Request::SetSuspended(value, reply) => {
                    self.state().suspended = value;
                    let _ = reply.send(());
                }
            }
            tokio::task::yield_now().await;
        }
    }

    pub async fn set_suspended(&'static self, value: bool) -> io::Result<()> {
        let (sender, receiver) = oneshot::channel();
        self.submit(Request::SetSuspended(value, sender));
        receiver.await.map_err(io::Error::other)
    }

    fn request<T: Send + 'static>(
        &'static self,
        update: impl FnOnce() -> T + Send + 'static,
    ) -> oneshot::Receiver<T> {
        self.request_with_late_reply(update, |_| {})
    }

    fn request_with_late_reply<T: Send + 'static>(
        &'static self,
        update: impl FnOnce() -> T + Send + 'static,
        late_reply: impl FnOnce(T) + Send + 'static,
    ) -> oneshot::Receiver<T> {
        let (sender, receiver) = oneshot::channel();
        self.submit(Request::Update(Box::new(move || {
            if let Err(reply) = sender.send(update()) {
                late_reply(reply);
            }
        })));
        receiver
    }

    pub fn call_with_oversized_timeout<T: Send + 'static>(
        &'static self,
        update: impl FnOnce() -> T + Send + 'static,
        late_reply: impl FnOnce(T) + Send + 'static,
    ) -> Option<T> {
        let mut receiver = self.request_with_late_reply(update, late_reply);
        // The invalid wait can still select a reply already in the mailbox.
        // Closing first makes concurrent replies either visible here or
        // available through the late reply callback.
        receiver.close();
        receiver.try_recv().ok()
    }

    pub async fn wait<T: Send + 'static>(
        &'static self,
        update: impl FnOnce() -> T + Send + 'static,
    ) -> io::Result<T> {
        self.request(update).await.map_err(io::Error::other)
    }

    pub async fn call<T: Send + 'static>(
        &'static self,
        timeout: Option<u64>,
        update: impl FnOnce() -> T + Send + 'static,
    ) -> io::Result<Option<T>> {
        let deadline = timeout.and_then(|ms| Instant::now().checked_add(Duration::from_millis(ms)));
        let mut receiver = self.request(update);
        if timeout != Some(0) {
            match deadline {
                None => return receiver.await.map(Some).map_err(io::Error::other),
                Some(at) => {
                    if let Ok(result) = tokio::time::timeout_at(at, &mut receiver).await {
                        return result.map(Some).map_err(io::Error::other);
                    }
                }
            }
        }
        match receiver.try_recv() {
            Ok(result) => Ok(Some(result)),
            Err(oneshot::error::TryRecvError::Empty) => Ok(None),
            Err(error) => Err(io::Error::other(error)),
        }
    }
}
