//! Maps that iterate in key order, against a sorted map for each version of them.

use super::*;
use std::cell::Cell;
use std::collections::BTreeMap;
use std::hash::Hasher;

thread_local! {
    static COMPARISONS: Cell<usize> = const { Cell::new(0) };
}

// A key whose hash some others have too, and which counts how often it is compared.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Key(u32);

impl Hash for Key {
    fn hash<H: Hasher>(&self, state: &mut H) {
        let own = if self.0.is_multiple_of(4) {
            self.0 % 3
        } else {
            self.0
        };
        own.hash(state);
    }
}

impl TermOrder for Key {
    fn term_cmp(&self, other: &Self) -> Ordering {
        COMPARISONS.set(COMPARISONS.get() + 1);
        self.0.cmp(&other.0)
    }
}

struct Random(u64);

impl Random {
    fn below(&mut self, limit: u32) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as u32 % limit
    }
}

fn check(map: &Map<Key, u32>, wanted: &BTreeMap<Key, u32>) {
    assert_eq!(map.len(), wanted.len());
    assert!(map.iter().eq(wanted.iter()), "not in the order of the keys");
    let mut stored: Vec<_> = map.unordered().collect();
    stored.sort();
    assert!(stored.into_iter().eq(wanted.iter()));
}

#[test]
fn every_version_of_a_map_iterates_in_key_order() {
    for (seed, keys) in [(1, 12), (2, 24), (3, 50), (4, 400), (5, 3000)] {
        let mut random = Random(seed);
        let mut versions = vec![(Map::new(), BTreeMap::new())];
        for step in 0..4000 {
            let at = random.below(versions.len() as u32) as usize;
            if random.below(20) == 0 {
                let copy = versions[at].clone();
                if versions.len() < 6 {
                    versions.push(copy);
                } else {
                    versions[at] = copy;
                }
            }
            let (map, wanted) = &mut versions[at];
            let key = Key(random.below(keys));
            // Times when the map grows, and times when it shrinks
            if random.below(10) < if step / 700 % 2 == 0 { 8 } else { 3 } {
                assert_eq!(map.insert(key.clone(), step), wanted.insert(key, step));
            } else {
                assert_eq!(map.remove_key(&key), wanted.remove(&key));
            }
            // Iterating now and then leaves an order from before some of the changes.
            if random.below(8) == 0 {
                check(map, wanted);
            }
        }
        for (map, wanted) in &versions {
            check(map, wanted);
        }
    }
}

#[test]
fn equal_maps_iterate_the_same_at_every_size() {
    for size in [0, 1, 2, 3, 15, 16, 17, 18, 32, 33, 100, 1000] {
        let up: Map<Key, u32> = (0..size).map(|n| (Key(n), n)).collect();
        let down: Map<Key, u32> = (0..size).rev().map(|n| (Key(n), n)).collect();
        let scrambled: Map<Key, u32> = (0..size)
            .map(|n| (n * 7919) % 1009)
            .filter(|&n| n < size)
            .chain(0..size)
            .map(|n| (Key(n), n))
            .collect();
        assert!(
            up.iter().eq((0..size)
                .map(|n| (Key(n), n))
                .collect::<BTreeMap<_, _>>()
                .iter())
        );
        assert!(up.iter().eq(down.iter()), "size {size}");
        assert!(up.iter().eq(scrambled.iter()), "size {size}");
    }
}

fn comparisons(work: impl FnOnce()) -> usize {
    COMPARISONS.set(0);
    work();
    COMPARISONS.get()
}

#[test]
fn a_new_key_is_merged_into_the_order_from_before() {
    let mut map: Map<Key, u32> = (0..10_000).rev().map(|n| (Key(n * 2), n)).collect();
    assert_eq!(map.iter().count(), 10_000);
    // A second iteration, and one after a new value or a removal, compare nothing.
    let same = comparisons(|| {
        *map.value_mut(&Key(8)).unwrap() = 1;
        map.insert(Key(10), 1);
        map.remove_key(&Key(12));
        assert_eq!(map.iter().count(), 9_999);
    });
    assert_eq!(same, 0);
    for shared in [false, true] {
        let old = shared.then(|| (map.clone(), map.clone()));
        map.insert(Key(if shared { 5001 } else { 5003 }), 0);
        let merged = comparisons(|| assert!(map.iter().count() >= 10_000));
        assert!((1..=40).contains(&merged) || shared, "{merged} comparisons");
        drop(old);
    }
    map.insert(Key(5005), 0);
    let merged = comparisons(|| assert_eq!(map.iter().count(), 10_002));
    assert!((1..=40).contains(&merged), "{merged} comparisons in parts");
}

#[test]
fn ascending_keys_are_in_order_as_they_are_stored() {
    let mut map: Map<Key, u32> = (0..1_000).map(|n| (Key(n), n)).collect();
    assert_eq!(map.iter().count(), 1_000);
    map.insert(Key(1_000), 0);
    let checked = comparisons(|| assert_eq!(map.iter().count(), 1_001));
    assert!(checked <= 2, "{checked} comparisons for one more key");
    let flat = map.index.as_ref().expect("a flat map");
    assert!(matches!(flat.order.known(), Some(KeyPlaces::Stored)));
}

#[test]
fn changes_and_lookups_do_not_look_for_the_order() {
    let mut map: Map<Key, u32> = (0..500).rev().map(|n| (Key(n), n)).collect();
    let used = comparisons(|| {
        for n in 500..1_000 {
            let old = map.clone();
            map.insert(Key(1_500 - n), n);
            map.remove_key(&Key(n - 500));
            assert!(old.get(&Key(n - 500)).is_some());
            assert_eq!(map.unordered().count(), 500);
        }
    });
    assert_eq!(used, 0);
}

#[test]
fn a_literal_is_a_map_like_others() {
    let mut map = Map::from_literal(vec![Some(("a", 1)), Some(("c", 2))]);
    assert_eq!((map.len(), map.get(&"c")), (2, Some(&2)));
    map.insert("b", 3);
    assert!(map.iter().map(|(key, _)| *key).eq(["a", "b", "c"]));
    assert!(Map::<i64, i64>::from_literal(Vec::new()).is_empty());
}

#[test]
fn integers_atoms_and_tuples_have_the_order_of_erlang() {
    let map = Map::from([("west", 4), ("north", 1), ("east", 2)]);
    let names: Vec<_> = map.iter().map(|(key, _)| *key).collect();
    assert_eq!(names, ["east", "north", "west"]);
    let map = Map::from([(3_i64, 1), (-7, 2), (0, 3)]);
    assert!(map.iter().map(|(key, _)| *key).eq([-7, 0, 3]));
    let map = Map::from([
        (ExnShared::new((2_i64, "a")), 1),
        (ExnShared::new((1, "b")), 2),
        (ExnShared::new((1, "a")), 3),
    ]);
    assert!(map.iter().map(|(_, value)| *value).eq([3, 2, 1]));
}
