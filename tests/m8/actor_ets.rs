use super::{
    Actor, ActorId, ActorReference, Deadline, Protection, TableError, TableIdentifier, TableKind,
    TableObject, TableOptions, run_actors,
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum Event {
    Insert,
    Stop,
    Down,
    Published(TableIdentifier),
    Inserted(bool),
    Stored,
}

fn down(_: ActorReference, _: ActorId, _: &'static str) -> Event {
    Event::Down
}

#[test]
fn table_cleanup_precedes_the_owner_down_message() {
    run_actors(|root: Actor<Event>| async move {
        let parent = root.pid();
        let child = root
            .spawn(move |child| async move {
                let table = child
                    .create_table(
                        "tracked",
                        TableOptions {
                            named: true,
                            kind: TableKind::Set,
                            protection: Protection::Protected,
                        },
                    )
                    .unwrap();
                child
                    .insert_table(
                        table,
                        vec![(
                            b"key".to_vec(),
                            TableObject::new(b"value".to_vec(), Event::Stored),
                        )],
                        false,
                    )
                    .unwrap();
                child.post(parent, Event::Published(table));
                child
                    .receive(Deadline::Infinite, |event| {
                        (event == &Event::Stop).then_some(())
                    })
                    .await;
            })
            .unwrap();
        root.monitor(child, down).unwrap();
        let table = root
            .receive(Deadline::Infinite, |event| match event {
                Event::Published(table) => Some(*table),
                _ => None,
            })
            .await
            .unwrap();
        assert_eq!(
            root.lookup_table(table, b"key".to_vec()).unwrap(),
            [Event::Stored]
        );
        assert_eq!(
            root.insert_table(table, Vec::new(), false),
            Err(TableError::Access)
        );
        root.post(child, Event::Stop);
        assert_eq!(
            root.receive(Deadline::Infinite, |event| Some(event.clone()))
                .await,
            Some(Event::Down)
        );
        assert_eq!(
            root.lookup_table(table, b"key".to_vec()),
            Err(TableError::UnknownTable)
        );
    })
    .unwrap();
}

#[test]
fn concurrent_insert_new_reserves_a_key_once() {
    run_actors(|root: Actor<Event>| async move {
        let table = root
            .create_table(
                "unique",
                TableOptions {
                    named: false,
                    kind: TableKind::Set,
                    protection: Protection::Public,
                },
            )
            .unwrap();
        let parent = root.pid();
        let workers = [0, 1].map(|candidate| {
            root.spawn(move |child| async move {
                child
                    .receive(Deadline::Infinite, |event| {
                        (event == &Event::Insert).then_some(())
                    })
                    .await;
                let inserted = child
                    .insert_table(
                        table,
                        vec![(
                            b"key".to_vec(),
                            TableObject::new(vec![candidate], Event::Stored),
                        )],
                        true,
                    )
                    .unwrap();
                child.post(parent, Event::Inserted(inserted));
            })
            .unwrap()
        });
        for worker in workers {
            root.post(worker, Event::Insert);
        }
        let mut responses = Vec::new();
        for _ in 0..2 {
            let inserted = root
                .receive(Deadline::Infinite, |event| match event {
                    Event::Inserted(inserted) => Some(*inserted),
                    _ => None,
                })
                .await
                .unwrap();
            responses.push(inserted);
        }
        responses.sort();
        assert_eq!(responses, [false, true]);
        assert_eq!(
            root.lookup_table(table, b"key".to_vec()).unwrap(),
            [Event::Stored]
        );
    })
    .unwrap();
}
