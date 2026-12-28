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
        // A matching reference with a layout the compiler missed must
        // fail immediately, including for an infinite receive.
        let mut unexpected = pin!(gen_server::call(
            &caller,
            Some(server.pid()),
            None,
            |pid, reference| Packet::Request(pid, reference, false),
            CallProtocol {
                down: |reference, _, _| Packet::Down(reference),
                select: |message, reference| match message {
                    Packet::Reply(id) if *id == reference => Some(Call::<(), _>::UnexpectedReply),
                    _ => None,
                },
            }
        ));
        poll_fn(|cx| {
            assert!(unexpected.as_mut().poll(cx).is_pending());
            Poll::Ready(())
        })
        .await;
        let reference = server
            .receive(Deadline::Infinite, |packet| match packet {
                Packet::Request(_, reference, _) => Some(*reference),
                _ => None,
            })
            .await
            .unwrap();
        gen_server::reply(&server, caller.pid(), reference, Packet::Reply(reference));
        poll_fn(|cx| {
            let Poll::Ready(Err(error)) = unexpected.as_mut().poll(cx) else {
                panic!("unknown reply did not fail immediately");
            };
            assert!(
                error
                    .to_string()
                    .contains("unexpected GenServer reply layout")
            );
            Poll::Ready(())
        })
        .await;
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

#[test]
fn cancel_start_interrupts_a_trapping_child_outside_receive() {
    run_actors(|caller: Actor<&'static str>| async move {
        caller.set_trap_exit(true);
        let (entered, started) = tokio::sync::oneshot::channel();
        let (pid, completed) = caller
            .spawn_confirmed(
                move |child| async move {
                    child.set_trap_exit(true);
                    assert!(child.register_server("initializing").is_ok());
                    entered.send(()).unwrap();
                    std::future::pending::<()>().await;
                },
                Some(|_, _| "EXIT"),
            )
            .unwrap();
        // Synchronize on the initializer itself, independent of the
        // scheduler or how long it takes for a real timer to expire.
        started.await.unwrap();
        assert_eq!(caller.whereis("initializing"), Some(pid));
        caller.monitor(pid, |_, _, reason| reason).unwrap();
        let reason = gen_server::cancel_start(&caller, pid, completed)
            .await
            .unwrap();
        assert_eq!(reason, "killed");
        assert!(!caller.is_alive(pid));
        assert_eq!(caller.whereis("initializing"), None);
        assert_eq!(
            caller
                .receive(Deadline::Immediate, |packet| Some(*packet))
                .await,
            Some("killed")
        );
        assert_eq!(
            caller
                .receive(Deadline::Immediate, |packet| Some(*packet))
                .await,
            None
        );
    })
    .unwrap();
}

#[test]
fn partial_multi_call_revokes_pending_tags_and_flushes_only_its_own_replies() {
    use std::sync::{OnceLock, atomic::Ordering};

    for early in [false, true] {
        run_actors(move |caller: Actor<Packet>| async move {
            let server: Actor<Packet> = Actor::new(caller.system.clone()).unwrap();
            caller
                .system
                .tasks
                .lock()
                .unwrap()
                .endpoints
                .insert(server.pid().process, server.record());
            let unrelated = caller.make_ref().unwrap();
            caller.post(caller.pid(), Packet::Reply(unrelated));
            // The first call gets the last representable reference. The
            // second allocation fails deterministically in this isolated system.
            caller
                .system
                .next_reference
                .store(u64::MAX / 2, Ordering::Relaxed);
            let first = OnceLock::new();
            let nodes = (0..2).map(|index| {
                if index == 1 && early {
                    let tag = *first.get().expect("first call dispatched");
                    gen_server::reply(&server, caller.pid(), tag, Packet::Reply(tag));
                }
                "nonode@nohost"
            });
            let result = gen_server::multi_call(
                &caller,
                nodes,
                Some(server.pid()),
                None,
                |pid, tag| {
                    first.set(tag).unwrap();
                    Packet::Request(pid, tag, false)
                },
                CallProtocol {
                    down: |tag, _, _| Packet::Down(tag),
                    select: |_, _| Some(Call::Reply(())),
                },
                |message| match *message {
                    Packet::Reply(tag) | Packet::Down(tag) => Some(tag),
                    _ => None,
                },
            )
            .await;
            assert!(result.is_err());
            let tag = *first.get().unwrap();
            assert!(caller.system.tasks.lock().unwrap().monitors.is_empty());
            gen_server::reply(&server, caller.pid(), tag, Packet::Reply(tag));
            let next = caller
                .receive(Deadline::Immediate, |message| Some(*message))
                .await;
            assert!(matches!(next, Some(Packet::Reply(id)) if id == unrelated));
            assert!(
                caller
                    .receive(Deadline::Immediate, |_| Some(()))
                    .await
                    .is_none()
            );
            caller
                .system
                .tasks
                .lock()
                .unwrap()
                .endpoints
                .remove(&server.pid().process);
        })
        .unwrap();
    }
}
