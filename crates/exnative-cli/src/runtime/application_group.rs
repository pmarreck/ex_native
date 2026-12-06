use super::{Actor, ActorId, ActorTasks, ExitReason};
use std::io;
use std::pin::pin;

pub(super) struct Group {
    app: &'static str,
    forward_io: ActorId,
    closing: bool,
}

impl<M, R: ExitReason> ActorTasks<M, R> {
    fn kill_application_members(&self, leader: ActorId) -> bool {
        let mut living = false;
        for (&id, process) in &self.endpoints {
            if id != leader.process && process.group_leader == leader {
                living = true;
                if process.signals.received_exit.set(R::atom("killed")).is_ok() {
                    process.signals.ready.notify_one();
                }
            }
        }
        living
    }

    pub(super) fn departed_application_group(&mut self, pid: ActorId, leader: ActorId) -> bool {
        if self.application_groups.remove(&pid.process).is_some() {
            self.kill_application_members(pid);
            return true;
        }
        self.application_groups.contains_key(&leader.process)
    }
}

impl<M, R: ExitReason, D: Default> Actor<M, R, D> {
    pub(super) fn register_application_group(
        &self,
        leader: ActorId,
        app: &'static str,
    ) -> io::Result<()> {
        let upstream = self.route_application_io(self.group_leader());
        let mut tasks = self.system.tasks.lock().unwrap();
        let record = tasks
            .endpoints
            .get_mut(&leader.process)
            .ok_or_else(|| io::Error::other("application group leader has exited"))?;
        record.group_leader = leader;
        tasks.application_groups.insert(
            leader.process,
            Group {
                app,
                forward_io: upstream,
                closing: false,
            },
        );
        Ok(())
    }

    pub(super) async fn stop_application_group(&self) {
        let leader = self.pid();
        loop {
            let mut changed = pin!(self.system.application_group_changed.notified());
            changed.as_mut().enable();
            let living = {
                let mut tasks = self.system.tasks.lock().unwrap();
                let Some(group) = tasks.application_groups.get_mut(&leader.process) else {
                    return;
                };
                group.closing = true;
                tasks.kill_application_members(leader)
            };
            if !living {
                return;
            }
            changed.await;
        }
    }

    pub(super) fn discard_application_registration(&self) {
        self.system
            .tasks
            .lock()
            .unwrap()
            .application_groups
            .remove(&self.pid().process);
    }

    pub fn route_application_io(&self, pid: ActorId) -> ActorId {
        if pid.runtime != self.system.identity {
            return pid;
        }
        self.system
            .tasks
            .lock()
            .unwrap()
            .application_groups
            .get(&pid.process)
            .map_or(pid, |group| group.forward_io)
    }

    pub fn process_application(&self, pid: ActorId) -> Option<&'static str> {
        if pid.runtime != self.system.identity {
            return None;
        }
        let tasks = self.system.tasks.lock().unwrap();
        let group = tasks.endpoints.get(&pid.process)?.group_leader;
        tasks
            .application_groups
            .get(&group.process)
            .map(|group| group.app)
    }
}

impl Group {
    pub(super) fn is_closing(&self) -> bool {
        self.closing
    }
}
