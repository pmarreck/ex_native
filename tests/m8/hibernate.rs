use super::{Actor, Deadline, run_actors};
use std::future::{Future, poll_fn};
use std::pin::{Pin, pin};
use std::sync::Arc;
use std::task::Poll;

type ActorContext = Actor<u32>;
#[derive(Debug)]
enum RuntimeError {
    UnsupportedActorOption(&'static str),
    Resumed,
}

#[test]
fn old_stack_is_dropped_before_sleep_and_control_never_returns() {
    run_actors(|actor: ActorContext| async move {
        let frame = Arc::new(());
        let lifetime = Arc::downgrade(&frame);
        let pid = actor.pid();
        let entry = async move {
            let _frame = frame;
            hibernate::suspend(Box::new(move |actor| {
                Box::pin(async move {
                    assert_eq!(actor.pid(), pid);
                    assert_eq!(
                        actor
                            .receive(Deadline::Immediate, |message| Some(*message))
                            .await,
                        Some(42)
                    );
                    Err(RuntimeError::Resumed)
                })
            }))
            .await?;
            panic!("returned to old frame");
        };
        let mut running = pin!(hibernate::run(&actor, entry));
        poll_fn(|cx| {
            assert!(running.as_mut().poll(cx).is_pending());
            Poll::Ready(())
        })
        .await;
        assert!(lifetime.upgrade().is_none());
        actor.post(pid, 42);
        assert!(matches!(running.await, Err(RuntimeError::Resumed)));
    })
    .unwrap();
}

fn sleep_again(n: u32) -> Pin<Box<dyn Future<Output = Result<(), RuntimeError>> + Send>> {
    Box::pin(async move {
        if n == 0 {
            return Ok(());
        }
        hibernate::suspend(Box::new(move |_| sleep_again(n - 1))).await
    })
}

#[test]
fn repeated_hibernation_preserves_an_already_queued_message() {
    run_actors(|actor: ActorContext| async move {
        actor.post(actor.pid(), 73);
        hibernate::run(&actor, sleep_again(10_000)).await.unwrap();
        assert_eq!(
            actor
                .receive(Deadline::Immediate, |message| Some(*message))
                .await,
            Some(73)
        );
    })
    .unwrap();
}
