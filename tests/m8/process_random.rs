use super::*;
use crate::actor::{Actor, Deadline, run_actors};
use std::future::poll_fn;
use std::pin::Pin;
use std::task::{Context, Poll, Waker};

const SEED: [u64; 3] = [1, 2, 3];
const OTHER: [u64; 3] = [4, 5, 6];

fn unseeded() -> bool {
    RAND.with(|state| state.get().is_none()) && LEGACY.with(|state| state.get().is_none())
}

fn draws(count: usize) -> Vec<u64> {
    (0..count).map(|_| uniform_bounded(1_000_000)).collect()
}

/// Pending once, whatever the scheduler does.
async fn suspend() {
    let mut waited = false;
    poll_fn(|_| {
        if std::mem::replace(&mut waited, true) {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    })
    .await;
}

fn poll<T>(process: &mut Pin<Box<impl Future<Output = T>>>) -> Poll<T> {
    let mut context = Context::from_waker(Waker::noop());
    process.as_mut().poll(&mut context)
}

fn expected(seed: [u64; 3], count: usize) -> Vec<u64> {
    let mut process = Box::pin(per_process(async move {
        seed_exsss(seed);
        draws(count)
    }));
    match poll(&mut process) {
        Poll::Ready(values) => values,
        Poll::Pending => unreachable!("nothing suspends this process"),
    }
}

fn seeded(seed: [u64; 3]) -> impl Future<Output = Vec<u64>> {
    per_process(async move {
        assert!(unseeded());
        seed_exsss(seed);
        let mut values = draws(2);
        suspend().await;
        values.extend(draws(2));
        values
    })
}

#[test]
fn suspended_processes_keep_their_own_generators() {
    let mut first = Box::pin(seeded(SEED));
    let mut second = Box::pin(seeded(OTHER));
    assert!(poll(&mut first).is_pending());
    assert!(poll(&mut second).is_pending());
    assert_eq!(poll(&mut first), Poll::Ready(expected(SEED, 4)));
    assert_eq!(poll(&mut second), Poll::Ready(expected(OTHER, 4)));
}

#[test]
fn a_process_takes_its_generator_to_another_thread() {
    let mut process = Box::pin(seeded(SEED));
    assert!(poll(&mut process).is_pending());
    let values = std::thread::spawn(move || poll(&mut process))
        .join()
        .unwrap();
    assert_eq!(values, Poll::Ready(expected(SEED, 4)));
}

#[test]
fn a_new_process_inherits_no_generator() {
    // Even one that runs inside a poll of its seeded parent.
    let mut parent = Box::pin(per_process(async {
        seed_exsss(SEED);
        legacy_seed([1, 2, 3]);
        let mut values = draws(2);
        assert!(!unseeded());
        per_process(async {
            assert!(unseeded());
            assert!(draws(3).iter().all(|value| (1..=1_000_000).contains(value)));
            assert!(!unseeded());
        })
        .await;
        values.extend(draws(2));
        values
    }));
    assert_eq!(poll(&mut parent), Poll::Ready(expected(SEED, 4)));
}

#[test]
fn the_runtime_gives_each_actor_a_generator() {
    let values = run_actors(|root: Actor<(u8, bool, Vec<u64>)>| async move {
        assert!(unseeded());
        seed_exsss(SEED);
        let mut values = draws(2);
        for (name, seed) in [(0, SEED), (1, OTHER)] {
            let parent = root.pid();
            root.spawn(move |child| async move {
                let fresh = unseeded();
                seed_exsss(seed);
                child.post(parent, (name, fresh, draws(3)));
            })
            .unwrap();
        }
        for (name, seed) in [(0, SEED), (1, OTHER)] {
            let answer = root
                .receive(Deadline::Infinite, |event| {
                    (event.0 == name).then(|| event.clone())
                })
                .await;
            assert_eq!(answer, Some((name, true, expected(seed, 3))));
        }
        values.extend(draws(2));
        values
    })
    .unwrap();
    assert_eq!(values, expected(SEED, 4));
}
