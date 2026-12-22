use super::{
    Actor, ActorId, ActorReference, Deadline, Protection, TableError, TableIdentifier, TableKind,
    TableObject, TableOptions, run_actors,
};
use std::sync::Arc;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum Event {
    Insert,
    Stop,
    Down,
    Published(TableIdentifier),
    Inserted(bool),
    Stored,
    Payload(Arc<[u8]>),
}

fn field(row: &[u8], position: usize) -> Option<&[u8]> {
    row.split(|&byte| byte == b':').nth(position - 1)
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
                            keypos: 1,
                            kind: TableKind::Set,
                            protection: Protection::Protected,
                        },
                    )
                    .unwrap();
                child
                    .insert_table(
                        table,
                        vec![TableObject::new(b"key:value".to_vec(), Event::Stored)],
                        field,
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
            root.insert_table(table, Vec::new(), field, false),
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
                    keypos: 1,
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
                        vec![TableObject::new(
                            format!("key:{candidate}").into_bytes(),
                            Event::Stored,
                        )],
                        field,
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

#[test]
fn in_flight_registry_lookup_survives_shutdown_of_its_table_owner() {
    let (lookup, after) = run_actors(|reader: Actor<Event>| async move {
        let parent = reader.pid();
        let (owner, finished) = reader
            .spawn_confirmed(
                move |child| async move {
                    let table = child
                        .create_table(
                            "registry",
                            TableOptions {
                                named: true,
                                keypos: 1,
                                kind: TableKind::Set,
                                protection: Protection::Public,
                            },
                        )
                        .unwrap();
                    child
                        .insert_table(
                            table,
                            vec![TableObject::new(b"partition:1".to_vec(), Event::Stored)],
                            field,
                            false,
                        )
                        .unwrap();
                    child.post(parent, Event::Published(table));
                    std::future::pending::<()>().await;
                },
                None,
            )
            .unwrap();
        let table = reader
            .receive(Deadline::Infinite, |event| match event {
                Event::Published(table) => Some(*table),
                _ => None,
            })
            .await
            .unwrap();
        // Pause the reader between obtaining the name and taking the table
        // lock. Force owner cleanup to finish first, as another scheduler
        // can do while a dispatch task is inside its last poll.
        reader.system.begin_shutdown();
        assert_eq!(finished.await.unwrap(), "shutdown");
        assert!(!reader.is_alive(owner));
        let lookup = reader.lookup_table(table, b"partition".to_vec());
        assert!(reader.system.shutdown().await);
        (lookup, reader.table_info(table))
    })
    .unwrap();
    assert_eq!(lookup, Ok(vec![Event::Stored]));
    assert_eq!(after, None);
}

#[test]
fn shared_payload_lives_until_its_last_mailbox_table_or_reader_releases_it() {
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Last {
        Mailbox,
        Table,
        Reader,
    }

    let observations = run_actors(|root: Actor<Event>| async move {
        let mut observations = Vec::new();
        for last in [Last::Mailbox, Last::Table, Last::Reader] {
            let (child, finished) = root
                .spawn_confirmed(
                    |child| async move {
                        // Select past the payload and leave it queued until exit.
                        child
                            .receive(Deadline::Infinite, |event| {
                                (event == &Event::Stop).then_some(())
                            })
                            .await;
                    },
                    None,
                )
                .unwrap();
            let table = root
                .create_table(
                    "payload",
                    TableOptions {
                        named: false,
                        keypos: 1,
                        kind: TableKind::Set,
                        protection: Protection::Protected,
                    },
                )
                .unwrap();
            let bytes = Arc::<[u8]>::from(&b"shared"[..]);
            let witness = Arc::downgrade(&bytes);
            root.post(child, Event::Payload(bytes.clone()));
            root.insert_table(
                table,
                vec![TableObject::new(
                    b"key:value".to_vec(),
                    Event::Payload(bytes),
                )],
                field,
                false,
            )
            .unwrap();
            let mut reader = root.lookup_table(table, b"key".to_vec()).unwrap();
            let [Event::Payload(value)] = reader.as_slice() else {
                panic!("missing shared payload");
            };
            assert!(Arc::ptr_eq(value, &witness.upgrade().unwrap()));

            if last != Last::Reader {
                reader.clear();
            }
            if last != Last::Table {
                root.delete_table(table).unwrap();
            }
            // DOWN can arrive before destructors finish. Wait for confirmed
            // exit before making any assertion about the closed inbox.
            let alive = || witness.upgrade().as_deref() == Some(&b"shared"[..]);
            let before_exit = alive();
            root.post(child, Event::Stop);
            assert_eq!(finished.await.unwrap(), "normal");
            let before_release = match last {
                Last::Mailbox => before_exit,
                Last::Table => {
                    let retained = alive();
                    root.delete_table(table).unwrap();
                    retained
                }
                Last::Reader => {
                    let retained = alive();
                    drop(reader);
                    retained
                }
            };
            observations.push((last, before_release, witness.upgrade().is_none()));
        }
        observations
    })
    .unwrap();
    // Actor panics are reported to the caller as a generic root failure.
    // Assert here so regressions identify the last owner and the phase.
    for (last, retained, released) in observations {
        assert!(retained, "released while held by {last:?}");
        assert!(released, "retained after {last:?}");
    }
}
