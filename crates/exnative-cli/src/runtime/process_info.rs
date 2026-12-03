impl<M, R: ExitReason, D: Default> Actor<M, R, D> {
    pub fn process_registered_name(&self, pid: ActorId) -> Option<Option<&'static str>> {
        self.read_process(pid, |_, process| process.name)
    }

    pub fn process_trap_exit(&self, pid: ActorId) -> Option<bool> {
        self.read_process(pid, |_, process| process.trap_exit)
    }

    pub fn process_links(&self, pid: ActorId) -> Option<Vec<ActorId>> {
        self.read_process(pid, |_, process| {
            process
                .links
                .keys()
                .map(|&process| ActorId {
                    runtime: pid.runtime,
                    process,
                })
                .collect()
        })
    }

    pub fn process_monitored_by(&self, pid: ActorId) -> Option<Vec<ActorId>> {
        self.read_process(pid, |tasks, process| {
            process
                .watched_by
                .iter()
                .map(|id| tasks.monitors[id].observer)
                .collect()
        })
    }

    pub fn process_message_count(&self, pid: ActorId) -> Option<usize> {
        if pid.runtime != self.system.identity {
            return None;
        }
        #[allow(unused_mut)]
        let mut tasks = self.system.tasks.lock().unwrap();
        let mailbox = tasks
            .endpoints
            .get(&pid.process)?
            .endpoint
            .mailbox
            .upgrade()?;
        let mut queue = mailbox.queue.lock().unwrap();
        let pending = queue.as_mut()?;
        #[cfg(not(feature = "actor-aliases"))]
        let count = pending.len();
        #[cfg(feature = "actor-aliases")]
        let (count, admission) = {
            let admission = pending.admit(&self.system.aliases, Deadline::Infinite);
            let count = pending.ready.iter().map(VecDeque::len).sum();
            (count, admission)
        };
        drop(queue);
        #[cfg(feature = "actor-aliases")]
        for reference in admission.retired {
            tasks.remove_monitor(reference.get());
        }
        drop(tasks);
        #[cfg(feature = "actor-aliases")]
        drop(admission.rejected);
        Some(count)
    }

    fn read_process<T>(
        &self,
        pid: ActorId,
        snapshot: impl FnOnce(&ActorTasks<M, R>, &ProcessRecord<M, R>) -> T,
    ) -> Option<T> {
        if pid.runtime != self.system.identity {
            return None;
        }
        let tasks = self.system.tasks.lock().unwrap();
        tasks
            .endpoints
            .get(&pid.process)
            .map(|record| snapshot(&tasks, record))
    }
}
