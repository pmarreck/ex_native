use super::{Actor, Deadline, MonitorAliasMode, MonitorDestination, run_actors};

#[test]
fn self_references_never_install_a_monitor_or_alias() {
    run_actors(|actor: Actor<u32>| async move {
        let me = actor.pid();
        assert!(actor.register(me, "mine").is_ok());
        let plain = actor.monitor(me, |_, _, _| 1).unwrap();
        let mut issued = vec![plain];
        for mode in [
            None,
            Some(MonitorAliasMode::Explicit),
            Some(MonitorAliasMode::Demonitor),
            Some(MonitorAliasMode::ReplyDemonitor),
        ] {
            for target in [
                MonitorDestination::Process(me),
                MonitorDestination::Registered("mine"),
            ] {
                let reference = actor
                    .monitor_configured(target, mode, false, |_, _, _| 2)
                    .unwrap();
                assert!(!issued.contains(&reference));
                issued.push(reference);
            }
        }
        assert!(actor.system.tasks.lock().unwrap().monitors.is_empty());
        for reference in issued {
            actor.post_alias(reference, 3, false);
            assert!(!actor.demonitor(reference));
            assert!(!actor.unalias(reference));
        }
        assert_eq!(
            actor
                .receive(Deadline::Immediate, |value| Some(*value))
                .await,
            None
        );
    })
    .unwrap();
}
