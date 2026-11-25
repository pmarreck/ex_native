fn main() {
    use actor_runtime::{ActorId, ActorReference, Deadline, run_actors};
    use std::time::Duration;
    use tokio::time::Instant;

    fn down(
        reference: ActorReference,
        pid: ActorId,
        reason: &'static str,
    ) -> (ActorReference, ActorId, &'static str) {
        (reference, pid, reason)
    }

    run_actors(|root| async move {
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
    println!("actor panic isolated");
}
