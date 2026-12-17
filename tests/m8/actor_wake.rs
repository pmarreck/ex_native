use super::{Actor, Deadline, run_actors};
use std::future::{Future, poll_fn};
use std::pin::pin;
use std::task::Poll;

#[test]
fn wake_preserves_pending_messages_and_fifo_order() {
    run_actors(|actor: Actor<u32>| async move {
        {
            let mut waiting = pin!(actor.wait_for_message());
            poll_fn(|cx| {
                assert!(waiting.as_mut().poll(cx).is_pending());
                Poll::Ready(())
            })
            .await;
            actor.post(actor.pid(), 10);
            actor.post(actor.pid(), 20);
            waiting.await;
        }
        actor.wait_for_message().await;
        for expected in [10, 20] {
            assert_eq!(
                actor
                    .receive(Deadline::Immediate, |value| Some(*value))
                    .await,
                Some(expected)
            );
        }
        // A notification permit left over from an earlier send cannot wake
        // the process again once both messages have been consumed.
        let mut waiting = pin!(actor.wait_for_message());
        poll_fn(|cx| {
            assert!(waiting.as_mut().poll(cx).is_pending());
            Poll::Ready(())
        })
        .await;
    })
    .unwrap();
}

#[cfg(feature = "actor-aliases")]
#[test]
fn revoked_alias_does_not_wake_the_process() {
    use super::AliasMode;
    run_actors(|actor: Actor<u32>| async move {
        let revoked = actor.alias(AliasMode::Explicit, false).unwrap();
        actor.post_alias(revoked, 10, false);
        assert!(actor.unalias(revoked));
        {
            let mut waiting = pin!(actor.wait_for_message());
            poll_fn(|cx| {
                assert!(waiting.as_mut().poll(cx).is_pending());
                Poll::Ready(())
            })
            .await;
            let live = actor.alias(AliasMode::Reply, true).unwrap();
            actor.post_alias(live, 20, true);
            waiting.await;
            assert!(!actor.unalias(live));
        }
        assert_eq!(
            actor
                .receive(Deadline::Immediate, |value| Some(*value))
                .await,
            Some(20)
        );
        assert_eq!(
            actor
                .receive(Deadline::Immediate, |value| Some(*value))
                .await,
            None
        );
    })
    .unwrap();
}
