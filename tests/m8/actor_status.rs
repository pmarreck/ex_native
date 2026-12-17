use super::process_status::{Status, track};
use std::future::{Future, poll_fn};
use std::pin::pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Wake, Waker};

#[derive(Default)]
struct Scheduler(Mutex<u32>);

impl Wake for Scheduler {
    fn wake(self: Arc<Self>) {
        *self.0.lock().unwrap() += 1;
    }
}

#[test]
fn actor_status_tracks_wakes_inside_and_between_polls() {
    let first = Arc::new(Scheduler::default());
    let second = Arc::new(Scheduler::default());
    let waker = Waker::from(first.clone());
    let mut cx = Context::from_waker(&waker);
    let status = Arc::new(Status::default());
    let saved = Mutex::new(None);
    let mut step = 0;
    let body = poll_fn(|cx| {
        assert_eq!(status.read(), "running");
        step += 1;
        match step {
            1 => {
                cx.waker().wake_by_ref();
                assert_eq!(status.read(), "running");
                Poll::Pending
            }
            2 => {
                *saved.lock().unwrap() = Some(cx.waker().clone());
                Poll::Pending
            }
            3 => Poll::Ready(42),
            _ => unreachable!(),
        }
    });
    let mut actor = pin!(track(&status, body));
    assert_eq!(status.read(), "runnable");
    assert_eq!(actor.as_mut().poll(&mut cx), Poll::Pending);
    assert_eq!(status.read(), "runnable");
    assert_eq!(*first.0.lock().unwrap(), 1);

    let waker = Waker::from(second.clone());
    let mut cx = Context::from_waker(&waker);
    assert_eq!(actor.as_mut().poll(&mut cx), Poll::Pending);
    assert_eq!(status.read(), "waiting");
    let signal = saved.lock().unwrap().take().unwrap();
    signal.wake_by_ref();
    assert_eq!(*second.0.lock().unwrap(), 1);
    assert_eq!(status.read(), "runnable");
    assert_eq!(actor.as_mut().poll(&mut cx), Poll::Ready(42));
    signal.wake();
    assert_eq!(status.read(), "exiting");
}
