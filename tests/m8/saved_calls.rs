use super::{Actor, SaveCallsError, SavedCall, run_actors};

#[test]
fn recording_is_bounded_and_configuration_is_per_actor() {
    run_actors(|caller: Actor<()>| async move {
        let other: Actor<()> = Actor::new(caller.system.clone()).unwrap();
        let target = other.pid();
        caller
            .system
            .tasks
            .lock()
            .unwrap()
            .endpoints
            .insert(target.process, other.record());
        assert_eq!(caller.process_last_calls(target), Some(None));
        assert_eq!(caller.set_saved_calls(target, Some(3)), Ok(0));
        assert_eq!(caller.process_last_calls(target), Some(Some(vec![])));
        let call = SavedCall::Function("erlang", "send", 2);
        for event in [
            SavedCall::Timeout,
            SavedCall::Receive,
            call,
            SavedCall::Send,
        ] {
            other.record_call(event);
        }
        assert_eq!(caller.process_last_calls(caller.pid()), Some(None));
        for invalid in [None, Some(10_001), Some(usize::MAX)] {
            assert_eq!(
                caller.set_saved_calls(target, invalid),
                Err(SaveCallsError::InvalidLimit)
            );
        }
        assert_eq!(
            caller.process_last_calls(target),
            Some(Some(vec![SavedCall::Receive, call, SavedCall::Send]))
        );
        assert_eq!(caller.set_saved_calls(target, Some(3)), Ok(3));
        assert_eq!(caller.process_last_calls(target), Some(Some(vec![])));
        assert_eq!(caller.set_saved_calls(target, Some(10_000)), Ok(3));
        assert_eq!(caller.set_saved_calls(target, Some(0)), Ok(10_000));
        other.record_call(call);
        assert_eq!(caller.process_last_calls(target), Some(None));
        caller
            .system
            .tasks
            .lock()
            .unwrap()
            .endpoints
            .remove(&target.process);
        assert_eq!(caller.process_last_calls(target), None);
        assert_eq!(
            caller.set_saved_calls(target, None),
            Err(SaveCallsError::Missing)
        );
    })
    .unwrap();
}
