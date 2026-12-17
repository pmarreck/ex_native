mod process_status {
    use std::future::{Future, poll_fn};
    use std::pin::pin;
    use std::sync::{Arc, Mutex};
    use std::task::{Context, Poll, Wake, Waker};

    #[derive(Clone, Copy, Default)]
    enum Phase {
        #[default]
        Runnable,
        Running,
        WokenWhileRunning,
        Waiting,
        Exiting,
    }

    #[derive(Default)]
    pub(super) struct Status(Mutex<Phase>);

    impl Status {
        pub(super) fn read(&self) -> &'static str {
            match *self.0.lock().unwrap() {
                Phase::Running | Phase::WokenWhileRunning => "running",
                Phase::Runnable => "runnable",
                Phase::Waiting => "waiting",
                Phase::Exiting => "exiting",
            }
        }
    }

    struct Signal {
        scheduler: Waker,
        status: Arc<Status>,
    }

    impl Wake for Signal {
        fn wake(self: Arc<Self>) {
            self.wake_by_ref();
        }

        fn wake_by_ref(self: &Arc<Self>) {
            {
                let mut state = self.status.0.lock().unwrap();
                *state = match *state {
                    Phase::Running | Phase::WokenWhileRunning => Phase::WokenWhileRunning,
                    Phase::Waiting | Phase::Runnable => Phase::Runnable,
                    Phase::Exiting => Phase::Exiting,
                };
            }
            self.scheduler.wake_by_ref();
        }
    }

    // Track actual task polls, including IO, timers and hibernation. A wake
    // during a poll must survive that poll returning Pending. Only hold the
    // status lock while changing phase, never across a poll or a wake.
    pub(super) async fn track<F: Future>(status: &Arc<Status>, future: F) -> F::Output {
        let mut future = pin!(future);
        let mut cached: Option<(Waker, Waker)> = None;
        poll_fn(|cx| {
            if !cached
                .as_ref()
                .is_some_and(|(outer, _)| outer.will_wake(cx.waker()))
            {
                let signal = Signal {
                    scheduler: cx.waker().clone(),
                    status: status.clone(),
                };
                cached = Some((cx.waker().clone(), Waker::from(Arc::new(signal))));
            }
            let (_, waker) = cached.as_ref().unwrap();
            *status.0.lock().unwrap() = Phase::Running;
            let result = future.as_mut().poll(&mut Context::from_waker(waker));
            let mut state = status.0.lock().unwrap();
            *state = match result {
                Poll::Ready(_) => Phase::Exiting,
                Poll::Pending if matches!(*state, Phase::WokenWhileRunning) => Phase::Runnable,
                Poll::Pending => Phase::Waiting,
            };
            result
        })
        .await
    }
}
