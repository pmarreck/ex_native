#[cfg(test)]
#[path = "actor.rs"]
mod actor;

#[cfg(all(test, feature = "actor-random"))]
#[path = "random_runtime.rs"]
mod random_runtime;

#[cfg(all(test, not(feature = "actor-ets")))]
#[path = "ets.rs"]
mod ets;

#[cfg(test)]
mod tests {
    use super::actor::{
        Actor, ActorId, ActorReference, Deadline, Inbox, run_actors, run_root, wait_milliseconds,
    };
    use std::future::{Future, poll_fn};
    use std::pin::pin;
    use std::rc::Rc;
    use std::sync::Arc;
    use std::task::Poll;
    use std::time::Duration;
    use tokio::time::{Instant, advance, pause};

    fn run(test: impl Future<Output = ()>) {
        tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap()
            .block_on(async {
                pause();
                test.await;
            });
    }

    #[test]
    fn root_runs_inside_a_tokio_runtime_with_timers() {
        let local = Rc::new(42);
        let result = run_root(async {
            tokio::time::sleep(Duration::from_millis(1)).await;
            *local
        })
        .unwrap();
        assert_eq!(result, 42);
    }

    #[test]
    fn actor_root_runs_on_a_tokio_worker() {
        let caller = std::thread::current().id();
        let worker = run_actors(|_: Actor<()>| async {
            assert_eq!(
                tokio::runtime::Handle::current().runtime_flavor(),
                tokio::runtime::RuntimeFlavor::MultiThread,
            );
            std::thread::current().id()
        })
        .unwrap();
        assert_ne!(worker, caller);
    }

    #[test]
    fn root_and_child_exchange_messages_and_shutdown_drops_suspended_tasks() {
        let child_lifetime = Arc::new(());
        let observed = Arc::downgrade(&child_lifetime);
        let stale = run_actors(move |root| async move {
            let parent = root.pid();
            let child = root
                .spawn(move |actor| async move {
                    let _lifetime = child_lifetime;
                    let request = actor
                        .receive(Deadline::Infinite, |value| Some(*value))
                        .await;
                    actor.post(parent, request.unwrap() + 1);
                    actor.receive::<()>(Deadline::Infinite, |_| None).await;
                })
                .unwrap();
            assert_eq!(root.pid().runtime, child.runtime);
            assert_ne!(root.pid().process, child.process);
            root.post(child, 41);
            assert_eq!(
                root.receive(Deadline::Infinite, |value| Some(*value)).await,
                Some(42)
            );
            child
        })
        .unwrap();
        assert!(observed.upgrade().is_none());
        run_actors(move |root| async move {
            assert!(!root.is_alive(stale));
            root.post(stale, 5);
            assert_eq!(
                root.receive(Deadline::Immediate, |value| Some(*value))
                    .await,
                None
            );
        })
        .unwrap();
    }

    #[test]
    fn root_failure_also_cancels_children_and_identities_are_not_reused() {
        let child_lifetime = Arc::new(());
        let observed = Arc::downgrade(&child_lifetime);
        let first = run_actors(move |root| async move {
            let parent = root.pid();
            root.spawn(move |actor| async move {
                let _lifetime = child_lifetime;
                actor.post(parent, 42);
                actor.receive::<()>(Deadline::Infinite, |_| None).await;
            })
            .unwrap();
            assert_eq!(
                root.receive(Deadline::Infinite, |value| Some(*value)).await,
                Some(42)
            );
            Err::<(), _>(root.pid())
        })
        .unwrap()
        .unwrap_err();
        assert!(observed.upgrade().is_none());
        let second = run_actors(|root: super::actor::Actor<()>| async move { root.pid() }).unwrap();
        assert_eq!(first.process, second.process);
        assert_ne!(first.runtime, second.runtime);
    }

    #[test]
    fn concurrent_name_claims_have_one_winner_and_exit_releases_the_name() {
        run_actors(|root| async move {
            let parent = root.pid();
            let gate = Arc::new(tokio::sync::Barrier::new(3));
            let children = std::array::from_fn::<_, 2, _>(|_| {
                let gate = gate.clone();
                root.spawn(move |child| async move {
                    gate.wait().await;
                    let registered = child.register(child.pid(), "contested").is_ok();
                    child.post(parent, registered);
                    child
                        .receive(Deadline::Infinite, |message| Some(*message))
                        .await;
                })
                .unwrap()
            });
            gate.wait().await;
            let mut successful = 0;
            for _ in children {
                let accepted = root
                    .receive(
                        Deadline::At(Instant::now() + Duration::from_secs(3)),
                        |message| Some(*message),
                    )
                    .await
                    .unwrap();
                successful += u8::from(accepted);
            }
            assert_eq!(successful, 1);
            let winner = root.whereis("contested").unwrap();
            let remaining = children.into_iter().find(|id| *id != winner).unwrap();
            root.post(winner, true);
            tokio::time::timeout(Duration::from_secs(3), async {
                while root.is_alive(winner) {
                    tokio::task::yield_now().await;
                }
            })
            .await
            .unwrap();
            assert_eq!(root.whereis("contested"), None);
            assert!(root.register(remaining, "contested").is_ok());
            assert_eq!(root.whereis("contested"), Some(remaining));
        })
        .unwrap();
    }

    type Notification = (ActorReference, ActorId, &'static str);

    fn down(reference: ActorReference, pid: ActorId, reason: &'static str) -> Notification {
        (reference, pid, reason)
    }

    #[test]
    fn monitor_racing_with_exit_notifies_once_and_flush_covers_both_orders() {
        run_actors(|root| async move {
            tokio::time::timeout(Duration::from_secs(10), async {
                for _ in 0..64 {
                    let (quick, reference) = root.spawn_monitor(|_| async {}, down).unwrap();
                    assert_eq!(
                        root.receive(Deadline::Infinite, |message| Some(*message))
                            .await,
                        Some((reference, quick, "normal")),
                    );

                    let gate = Arc::new(tokio::sync::Barrier::new(2));
                    let child_gate = gate.clone();
                    let child = root
                        .spawn(move |child| async move {
                            child_gate.wait().await;
                            drop(child);
                        })
                        .unwrap();
                    gate.wait().await;
                    let reference = root.monitor(child, down).unwrap();
                    let (observed, pid, reason) = root
                        .receive(Deadline::Infinite, |message| Some(*message))
                        .await
                        .unwrap();
                    assert_eq!((observed, pid), (reference, child));
                    assert!(matches!(reason, "normal" | "noproc"), "{reason}");
                    assert!(!root.is_alive(child));
                    assert!(!root.demonitor(reference));

                    let gate = Arc::new(tokio::sync::Barrier::new(2));
                    let child_gate = gate.clone();
                    let child = root
                        .spawn(move |child| async move {
                            child_gate.wait().await;
                            drop(child);
                        })
                        .unwrap();
                    let reference = root.monitor(child, down).unwrap();
                    let unrelated = down(root.make_ref().unwrap(), root.pid(), "keep");
                    root.post(root.pid(), unrelated);
                    gate.wait().await;
                    root.demonitor(reference);
                    root.flush_monitor(|message| message.0 == reference);
                    while root.is_alive(child) {
                        tokio::task::yield_now().await;
                    }
                    assert_eq!(
                        root.receive(Deadline::Immediate, |message| Some(*message))
                            .await,
                        Some(unrelated),
                    );
                    assert_eq!(
                        root.receive(Deadline::Immediate, |message| Some(*message))
                            .await,
                        None,
                    );
                }
            })
            .await
            .unwrap();
        })
        .unwrap();
    }

    #[test]
    fn unlink_racing_with_exit_delivers_at_most_one_signal() {
        run_actors(|root| async move {
            assert!(!root.set_trap_exit(true));
            tokio::time::timeout(Duration::from_secs(10), async {
                for _ in 0..64 {
                    let gate = Arc::new(tokio::sync::Barrier::new(2));
                    let child_gate = gate.clone();
                    let child = root
                        .spawn_link(
                            move |child| async move {
                                child_gate.wait().await;
                                child.mark_exit("done");
                            },
                            |sender, reason| (sender, reason),
                        )
                        .unwrap();
                    assert!(root.link(child, |sender, reason| (sender, reason)));
                    gate.wait().await;
                    root.unlink(child);
                    while root.is_alive(child) {
                        tokio::task::yield_now().await;
                    }
                    let queued = root
                        .receive(Deadline::Immediate, |message| Some(*message))
                        .await;
                    assert!(queued.is_none() || queued == Some((child, "done")));
                    assert_eq!(
                        root.receive(Deadline::Immediate, |message| Some(*message))
                            .await,
                        None,
                    );
                }
            })
            .await
            .unwrap();
        })
        .unwrap();
    }

    #[test]
    fn worker_panic_notifies_monitor_and_leaves_sibling_running() {
        const CHILD_MODE: &str = "EXN_TEST_WORKER_PANIC";
        if std::env::var_os(CHILD_MODE).is_none() {
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "tests::worker_panic_notifies_monitor_and_leaves_sibling_running",
                    "--nocapture",
                ])
                .env(CHILD_MODE, "1")
                .env("TOKIO_WORKER_THREADS", "2")
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            assert!(String::from_utf8_lossy(&output.stdout).contains("test result: ok. 1 passed"),);
            assert_eq!(output.stderr, b"actor #PID<0.3.0> panicked\n");
            return;
        }

        run_actors(|root| async move {
            let parent = root.pid();
            let sibling = root
                .spawn(move |child| async move {
                    child
                        .receive(Deadline::Infinite, |message| Some(*message))
                        .await;
                    child.post(
                        parent,
                        down(child.make_ref().unwrap(), child.pid(), "alive"),
                    );
                })
                .unwrap();
            let (faulted, reference) = root
                .spawn_monitor(
                    |_| async {
                        tokio::task::yield_now().await;
                        panic!("sensitive Rust panic payload");
                    },
                    down,
                )
                .unwrap();
            let deadline = || Deadline::At(Instant::now() + Duration::from_secs(3));
            assert_eq!(
                root.receive(deadline(), |message| Some(*message)).await,
                Some((reference, faulted, "exnative_panic")),
            );
            assert!(!root.is_alive(faulted));
            assert!(root.is_alive(sibling));
            root.post(sibling, down(reference, parent, "continue"));
            let (_, pid, status) = root
                .receive(deadline(), |message| Some(*message))
                .await
                .unwrap();
            assert_eq!((pid, status), (sibling, "alive"));
        })
        .unwrap();
    }

    #[test]
    fn actor_wait_uses_monotonic_time_and_keeps_an_infinite_wait_pending() {
        run(async {
            let mut immediate = pin!(wait_milliseconds(Some(0)));
            let mut finite = pin!(wait_milliseconds(Some(5)));
            let mut infinite = pin!(wait_milliseconds(None));
            poll_fn(|cx| {
                assert!(immediate.as_mut().poll(cx).is_ready());
                assert!(finite.as_mut().poll(cx).is_pending());
                assert!(infinite.as_mut().poll(cx).is_pending());
                Poll::Ready(())
            })
            .await;
            advance(Duration::from_millis(2)).await;
            poll_fn(|cx| {
                assert!(finite.as_mut().poll(cx).is_pending());
                Poll::Ready(())
            })
            .await;
            advance(Duration::from_millis(8)).await;
            finite.await;
            poll_fn(|cx| {
                assert!(infinite.as_mut().poll(cx).is_pending());
                Poll::Ready(())
            })
            .await;
        });
    }

    #[test]
    fn earliest_matching_message_wins_and_other_messages_keep_order() {
        run(async {
            let (mut inbox, pid) = Inbox::for_test(ActorId {
                runtime: 1,
                process: 1,
            });
            for value in ["keep-first", "second-clause", "first-clause", "keep-last"] {
                pid.post_message(value);
            }
            assert_eq!(
                inbox
                    .receive(Deadline::Immediate, |value| match *value {
                        "first-clause" => Some(1),
                        "second-clause" => Some(2),
                        _ => None,
                    })
                    .await,
                Some(2),
            );
            for expected in ["keep-first", "first-clause", "keep-last"] {
                assert_eq!(
                    inbox
                        .receive(Deadline::Immediate, |value| Some(*value))
                        .await,
                    Some(expected)
                );
            }
            assert_eq!(
                inbox
                    .receive(Deadline::Immediate, |value| Some(*value))
                    .await,
                None
            );
        });
    }

    #[test]
    fn zero_timeout_has_a_fixed_snapshot() {
        run(async {
            let (mut inbox, pid) = Inbox::for_test(ActorId {
                runtime: 1,
                process: 1,
            });
            pid.post_message(1);
            assert_eq!(
                inbox
                    .receive(Deadline::Immediate, |value| {
                        if *value == 1 {
                            pid.post_message(2);
                            None
                        } else {
                            Some(*value)
                        }
                    })
                    .await,
                None,
            );
            for expected in [1, 2] {
                assert_eq!(
                    inbox
                        .receive(Deadline::Immediate, |value| Some(*value))
                        .await,
                    Some(expected)
                );
            }
        });
    }

    #[test]
    fn unmatched_arrivals_preserve_the_deadline_and_are_retained() {
        run(async {
            let (mut inbox, pid) = Inbox::for_test(ActorId {
                runtime: 1,
                process: 1,
            });
            let at = Instant::now() + Duration::from_millis(10);
            {
                let mut waiting =
                    pin!(inbox.receive(Deadline::At(at), |value| (*value == 9).then_some(*value)));
                poll_fn(|cx| {
                    assert!(waiting.as_mut().poll(cx).is_pending());
                    Poll::Ready(())
                })
                .await;
                advance(Duration::from_millis(4)).await;
                pid.post_message(1);
                poll_fn(|cx| {
                    assert!(waiting.as_mut().poll(cx).is_pending());
                    Poll::Ready(())
                })
                .await;
                advance(Duration::from_millis(7)).await;
                pid.post_message(9);
                assert_eq!(waiting.await, None);
            }
            for expected in [1, 9] {
                assert_eq!(
                    inbox
                        .receive(Deadline::Immediate, |value| Some(*value))
                        .await,
                    Some(expected)
                );
            }
        });
    }

    #[test]
    fn eligible_send_wakes_a_suspended_receiver_even_if_polled_after_deadline() {
        run(async {
            let (mut inbox, pid) = Inbox::for_test(ActorId {
                runtime: 1,
                process: 1,
            });
            let at = Instant::now() + Duration::from_millis(10);
            let mut waiting = pin!(inbox.receive(Deadline::At(at), |value| Some(*value)));
            poll_fn(|cx| {
                assert!(waiting.as_mut().poll(cx).is_pending());
                Poll::Ready(())
            })
            .await;
            advance(Duration::from_millis(3)).await;
            pid.post_message(123);
            advance(Duration::from_millis(10)).await;
            assert_eq!(waiting.await, Some(123));
        });
    }

    #[test]
    fn infinite_receive_resumes_at_the_first_unscanned_message() {
        run(async {
            let (mut inbox, pid) = Inbox::for_test(ActorId {
                runtime: 1,
                process: 1,
            });
            let mut visited = Vec::new();
            pid.post_message(1);
            pid.post_message(2);
            {
                let mut waiting = pin!(inbox.receive(Deadline::Infinite, |value| {
                    visited.push(*value);
                    (*value == 3).then_some(*value)
                }));
                poll_fn(|cx| {
                    assert!(waiting.as_mut().poll(cx).is_pending());
                    Poll::Ready(())
                })
                .await;
                pid.post_message(3);
                assert_eq!(waiting.await, Some(3));
            }
            assert_eq!(visited, [1, 2, 3]);
        });
    }

    #[test]
    fn stale_pid_does_not_keep_queued_values_alive() {
        let (inbox, old) = Inbox::for_test(ActorId {
            runtime: 1,
            process: 1,
        });
        let (_other_inbox, other) = Inbox::for_test(ActorId {
            runtime: 2,
            process: 1,
        });
        assert_eq!(
            old.id(),
            ActorId {
                runtime: 1,
                process: 1
            }
        );
        assert!(old == old.clone());
        assert!(old != other);
        let message = Arc::new(String::from("payload"));
        let weak = Arc::downgrade(&message);
        old.post_message(message.clone());
        drop(message);
        assert!(weak.upgrade().is_some());
        drop(inbox);
        assert!(weak.upgrade().is_none());
        let message = Arc::new(String::from("after exit"));
        old.post_message(message.clone());
        assert_eq!(Arc::strong_count(&message), 1);
    }
}
