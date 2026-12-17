impl<M, R: ExitReason, D: Default> Actor<M, R, D> {
    // Hibernation ends when a message can be received. Leave the message
    // and its position intact, including when it arrived before the wait.
    pub async fn wait_for_message(&self) {
        let inbox = self.inbox.lock().await;
        let mailbox = &inbox.mailbox;
        loop {
            #[cfg(not(feature = "actor-aliases"))]
            let ready = !mailbox.queue.lock().unwrap().as_ref().unwrap().is_empty();

            #[cfg(feature = "actor-aliases")]
            let ready = {
                let (ready, admission) = {
                    let mut guard = mailbox.queue.lock().unwrap();
                    let queue = guard.as_mut().unwrap();
                    let admission = queue.admit(&mailbox.aliases, Deadline::Infinite);
                    (queue.ready.iter().any(|lane| !lane.is_empty()), admission)
                };
                // As for receive, retire aliases outside the queue lock.
                drop(admission.rejected);
                self.retire_reply_monitors(admission.retired);
                ready
            };
            if ready {
                return;
            }
            // The inbox has a single reader. A concurrent enqueue leaves a
            // notification permit if it happens before this await.
            mailbox.ready.notified().await;
        }
    }
}
