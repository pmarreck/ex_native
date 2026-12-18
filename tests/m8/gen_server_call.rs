use super::gen_server::{self, Call, CallProtocol};
use super::{Actor, ActorId, ActorReference, Deadline, run_actors};
use std::future::{Future, poll_fn};
use std::pin::pin;
use std::task::Poll;

#[derive(Clone, Copy)]
enum Packet {
    Request(ActorId, ActorReference, bool),
    Reply(ActorReference),
    Down(ActorReference),
}

#[test]
fn call_monitor_is_published_with_the_request() {
    let premature = run_actors(|caller: Actor<Packet>| async move {
        // No server task runs concurrently. Inspect each phase of the call
        // without waiting for scheduler order or a real deadline.
        let server: Actor<Packet> = Actor::new(caller.system.clone()).unwrap();
        caller
            .system
            .tasks
            .lock()
            .unwrap()
            .endpoints
            .insert(server.pid().process, server.record());
        let monitor_exists = |reference: ActorReference| {
            caller
                .system
                .tasks
                .lock()
                .unwrap()
                .monitors
                .contains_key(&reference.value)
        };
        let protocol = CallProtocol {
            down: |reference, _, _| Packet::Down(reference),
            select: |message, reference| match message {
                Packet::Reply(id) if *id == reference => Some(Call::Reply(())),
                Packet::Down(id) if *id == reference => Some(Call::Exit("down")),
                _ => None,
            },
        };
        let mut pending = pin!(gen_server::call(
            &caller,
            Some(server.pid()),
            None,
            |pid, reference| Packet::Request(pid, reference, monitor_exists(reference)),
            protocol
        ));
        poll_fn(|cx| {
            assert!(pending.as_mut().poll(cx).is_pending());
            Poll::Ready(())
        })
        .await;
        let (pid, reference, premature) = server
            .receive(Deadline::Infinite, |packet| match packet {
                Packet::Request(pid, reference, premature) => Some((*pid, *reference, *premature)),
                _ => None,
            })
            .await
            .unwrap();
        assert_eq!(pid, caller.pid());
        assert!(monitor_exists(reference));
        gen_server::reply(&server, pid, reference, Packet::Reply(reference));
        assert!(matches!(pending.await.unwrap(), Call::Reply(())));
        assert!(!monitor_exists(reference));
        caller
            .system
            .tasks
            .lock()
            .unwrap()
            .endpoints
            .remove(&server.pid().process);
        premature
    })
    .unwrap();
    assert!(!premature, "monitor visible before request construction");
}

#[test]
fn missing_call_targets_do_not_publish_monitor_messages() {
    run_actors(|caller: Actor<Packet>| async move {
        let absent: Actor<Packet> = Actor::new(caller.system.clone()).unwrap();
        // This PID has no endpoint in the registry. A regular monitor
        // reports DOWN, but a failed synchronous request returns Missing.
        for target in [None, Some(absent.pid())] {
            let result = gen_server::call(
                &caller,
                target,
                None,
                |pid, reference| Packet::Request(pid, reference, false),
                CallProtocol {
                    down: |reference, _, _| Packet::Down(reference),
                    select: |_, _| Some(Call::Reply(())),
                },
            )
            .await
            .unwrap();
            assert!(matches!(result, Call::Missing));
        }
        let expected = caller
            .monitor(absent.pid(), |id, _, _| Packet::Down(id))
            .unwrap();
        let first = caller
            .receive(Deadline::Infinite, |packet| Some(*packet))
            .await;
        assert!(matches!(first, Some(Packet::Down(id)) if id == expected));
    })
    .unwrap();
}
