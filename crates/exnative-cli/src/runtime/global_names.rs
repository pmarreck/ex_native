// A standalone node has a distinct global namespace. Serialize both indexes
// with endpoint teardown so that a DOWN observer can immediately reuse a key.
#[derive(Default)]
struct GlobalNames {
    owners: BTreeMap<Vec<u8>, ActorId>,
    names: BTreeMap<u64, Vec<u8>>,
}

impl GlobalNames {
    fn release(&mut self, pid: ActorId) {
        if let Some(name) = self.names.remove(&pid.process) {
            self.owners.remove(&name);
        }
    }
}

impl<M, R: ExitReason, D: Default> Actor<M, R, D> {
    pub fn global_register(&self, name: Vec<u8>, pid: ActorId) -> bool {
        let mut tasks = self.system.tasks.lock().unwrap();
        if tasks.global.owners.contains_key(&name) {
            return false;
        }
        // OTP accepts an already dead PID and immediately loses its monitor.
        if pid.runtime != self.system.identity || !tasks.endpoints.contains_key(&pid.process) {
            return true;
        }
        if tasks.global.names.contains_key(&pid.process) {
            return false;
        }
        tasks.global.names.insert(pid.process, name.clone());
        tasks.global.owners.insert(name, pid);
        true
    }

    pub fn global_whereis(&self, name: &[u8]) -> Option<ActorId> {
        self.system.tasks.lock().unwrap().global.owners.get(name).copied()
    }

    pub fn global_unregister(&self, name: &[u8]) {
        let mut tasks = self.system.tasks.lock().unwrap();
        if let Some(owner) = tasks.global.owners.remove(name) {
            tasks.global.names.remove(&owner.process);
        }
    }
}

#[cfg(test)]
#[test]
fn duplicate_owner_does_not_change_either_index() {
    run_actors(|actor: Actor<u32>| async move {
        let pid = actor.pid();
        assert!(actor.global_register(vec![1], pid));
        assert!(!actor.global_register(vec![2], pid));
        assert_eq!(actor.global_whereis(&[2]), None);
        assert_eq!(actor.global_whereis(&[1]), Some(pid));
        actor.global_unregister(&[1]);
        assert!(actor.global_register(vec![2], pid));
        assert_eq!(actor.global_whereis(&[2]), Some(pid));
    })
    .unwrap();
}
