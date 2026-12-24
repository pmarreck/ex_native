fn main() {
    use actor_runtime::{
        Actor, ActorId, ActorReference, Deadline, RootOutcome, run_actor_application,
    };
    use std::{
        future::Future,
        pin::Pin,
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        },
        task::{Context, Poll},
        time::Duration,
    };
    use tokio::time::Instant;

    type Notification = (ActorReference, ActorId, &'static str);

    fn down(reference: ActorReference, pid: ActorId, reason: &'static str) -> Notification {
        (reference, pid, reason)
    }

    struct PanicOnDrop(&'static str);

    impl Future for PanicOnDrop {
        type Output = ();

        fn poll(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<()> {
            Poll::Ready(())
        }
    }

    impl Drop for PanicOnDrop {
        fn drop(&mut self) {
            panic!("{}", self.0);
        }
    }

    struct ShutdownPanic(Arc<AtomicBool>);

    impl Drop for ShutdownPanic {
        fn drop(&mut self) {
            assert!(
                !self.0.swap(true, Ordering::Relaxed),
                "duplicate shutdown cleanup"
            );
            panic!("sensitive shutdown cleanup");
        }
    }

    fn deadline() -> Deadline {
        Deadline::At(Instant::now() + Duration::from_secs(3))
    }

    async fn expect_panic(
        root: &Actor<Notification>,
        pid: ActorId,
        reference: ActorReference,
        context: &'static str,
    ) {
        assert_eq!(
            root.receive(deadline(), |message| Some(*message)).await,
            Some((reference, pid, "exnative_panic")),
            "{context}",
        );
        assert!(!root.is_alive(pid));
    }

    let cleaned = Arc::new(AtomicBool::new(false));
    let shutdown = Arc::clone(&cleaned);
    let outcome = run_actor_application(|root: Actor<Notification>| async move {
        let parent = root.pid();
        let sibling = root
            .spawn(move |child| async move {
                let message = child
                    .receive(Deadline::Infinite, |message| Some(*message))
                    .await;
                assert_eq!(message.map(|(_, _, reason)| reason), Some("continue"));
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
        expect_panic(&root, faulted, reference, "polling panic").await;
        let (faulted, reference) = root
            .spawn_monitor(|_| PanicOnDrop("sensitive future cleanup"), down)
            .unwrap();
        expect_panic(&root, faulted, reference, "future cleanup panic").await;
        let (faulted, reference) = root
            .spawn_monitor(|_| async { PanicOnDrop("sensitive result cleanup") }, down)
            .unwrap();
        expect_panic(&root, faulted, reference, "result cleanup panic").await;
        let (faulted, reference) = root
            .spawn_monitor(
                |_| async {
                    std::panic::panic_any(PanicOnDrop("sensitive panic payload cleanup"));
                },
                down,
            )
            .unwrap();
        expect_panic(&root, faulted, reference, "panic payload cleanup").await;
        assert!(root.is_alive(sibling));
        root.post(sibling, down(reference, parent, "continue"));
        let (_, pid, status) = root
            .receive(deadline(), |message| Some(*message))
            .await
            .unwrap();
        assert_eq!((pid, status), (sibling, "alive"));

        let (started, ready) = tokio::sync::oneshot::channel();
        root.spawn(move |_| async move {
            let _cleanup = ShutdownPanic(shutdown);
            started.send(()).unwrap();
            std::future::pending::<()>().await;
        })
        .unwrap();
        ready.await.unwrap();
    })
    .unwrap();
    assert!(matches!(outcome, RootOutcome::Completed(())));
    assert!(cleaned.load(Ordering::Relaxed));
    println!("actor panic isolated");
}
