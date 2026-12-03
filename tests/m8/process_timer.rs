use super::{Actor, ActorId, ActorReference, Deadline, TimerRecipient, run_actors};
use std::time::Duration;
use tokio::time::Instant;

#[derive(Clone, Debug, Eq, PartialEq)]
enum Event {
    Stop,
    Expired(ActorReference),
    Down,
}

fn down(_: ActorReference, _: ActorId, _: &'static str) -> Event {
    Event::Down
}

#[test]
fn timer_expiration_and_cancel_have_exactly_one_outcome() {
    run_actors(|root: Actor<Event>| async move {
        let expired = root
            .start_process_timer(
                TimerRecipient::Process(root.pid()),
                Instant::now(),
                Event::Expired,
            )
            .unwrap();
        assert_eq!(
            root.receive(Deadline::Infinite, |event| Some(event.clone()))
                .await,
            Some(Event::Expired(expired))
        );
        assert_eq!(root.read_process_timer(expired), None);
        assert_eq!(root.cancel_process_timer(expired), None);

        let later = Instant::now() + Duration::from_secs(900);
        let canceled = root
            .start_process_timer(TimerRecipient::Process(root.pid()), later, Event::Expired)
            .unwrap();
        assert!(root.read_process_timer(canceled).is_some());
        assert!(root.cancel_process_timer(canceled).is_some());
        assert_eq!(root.read_process_timer(canceled), None);
        assert_eq!(
            root.receive(Deadline::Immediate, |event| Some(event.clone()))
                .await,
            None
        );
    })
    .unwrap();
}

#[test]
fn process_timers_retire_with_their_recipient_but_names_are_late_bound() {
    run_actors(|root: Actor<Event>| async move {
        let name = "exnative_timer_lifetime_test";
        let child = root
            .spawn(|child| async move {
                child
                    .receive(Deadline::Infinite, |event| {
                        (event == &Event::Stop).then_some(())
                    })
                    .await;
            })
            .unwrap();
        root.monitor(child, down).unwrap();
        assert!(root.register(child, name).is_ok());
        let later = Instant::now() + Duration::from_secs(900);
        let for_process = root
            .start_process_timer(TimerRecipient::Process(child), later, Event::Expired)
            .unwrap();
        let for_name = root
            .start_process_timer(TimerRecipient::Name(name), later, Event::Expired)
            .unwrap();

        root.post(child, Event::Stop);
        assert_eq!(
            root.receive(Deadline::Infinite, |event| Some(event.clone()))
                .await,
            Some(Event::Down)
        );
        assert_eq!(root.read_process_timer(for_process), None);
        assert!(root.cancel_process_timer(for_name).is_some());
        let dead = root
            .start_process_timer(TimerRecipient::Process(child), later, Event::Expired)
            .unwrap();
        assert_eq!(root.read_process_timer(dead), None);

        assert!(root.register(root.pid(), name).is_ok());
        let named = root
            .start_process_timer(TimerRecipient::Name(name), Instant::now(), Event::Expired)
            .unwrap();
        assert_eq!(
            root.receive(Deadline::Infinite, |event| Some(event.clone()))
                .await,
            Some(Event::Expired(named))
        );
    })
    .unwrap();
}
