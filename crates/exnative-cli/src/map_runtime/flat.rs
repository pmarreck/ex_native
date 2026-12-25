//! Maps with one owner, small and large.

use super::*;
#[test]
fn the_test_secret_is_fixed() {
    assert_eq!(new_secret().hash_one(7u64), new_secret().hash_one(7u64));
    assert_eq!(key_hash(&7u64), key_hash(&7u64));
    assert_eq!(key_hash("text"), new_secret().hash_one("text"));
}

// The wiring is checked structurally rather than by sampling random keys:
// production draws from std's RandomState, and test builds use the fixed hasher.
#[test]
fn production_uses_the_random_state_and_tests_the_fixed_hasher() {
    let _: RandomState = production_secret();
    let _: std::hash::BuildHasherDefault<std::hash::DefaultHasher> = new_secret();
}
use std::hash::Hasher;

fn keys<K: Clone, V>(map: &Map<K, V>) -> Vec<K> {
    map.iter().map(|(key, _)| key.clone()).collect()
}

#[test]
fn iteration_follows_insertion_order_at_every_size() {
    for size in [0, 1, 2, 3, 4, 15, 16, 17, 18, 31, 32, 33, 100, 1000] {
        // Keys are scrambled so that neither numeric nor hash order matches.
        let order: Vec<u64> = (0..size as u64)
            .map(|n| n.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 20)
            .collect();
        let mut map = Map::new();
        for (position, key) in order.iter().enumerate() {
            assert_eq!(map.insert(*key, position), None);
        }
        assert_eq!(keys(&map), order, "size {size}");
        assert_eq!(map.len(), size);
        for (position, key) in order.iter().enumerate() {
            assert_eq!(map.get(key), Some(&position), "size {size}");
        }
    }
}

#[test]
fn replacing_a_value_keeps_the_key_position() {
    for size in [5usize, 40] {
        let mut map: Map<usize, usize> = (0..size).map(|n| (n, n)).collect();
        assert_eq!(map.insert(2, 99), Some(2));
        *map.value_mut(&3).unwrap() = 77;
        assert_eq!(keys(&map), (0..size).collect::<Vec<_>>());
        assert_eq!(map.get(&2), Some(&99));
        assert_eq!(map.get(&3), Some(&77));
        assert_eq!(map.len(), size);
    }
}

#[test]
fn removal_keeps_the_order_of_the_rest_and_their_lookups() {
    for size in [5usize, 17, 40] {
        let mut map: Map<usize, usize> = (0..size).map(|n| (n, n * 10)).collect();
        assert_eq!(map.remove_key(&1), Some(10));
        assert_eq!(map.remove_key(&1), None);
        assert_eq!(map.remove_key(&size), None);
        let rest: Vec<_> = (0..size).filter(|&n| n != 1).collect();
        assert_eq!(keys(&map), rest);
        // Every later key moved down a position and is still found.
        for &key in &rest {
            assert_eq!(map.get(&key), Some(&(key * 10)));
        }
        assert_eq!(map.len(), size - 1);
        // A removed key inserted again goes to the end.
        assert_eq!(map.insert(1, 11), None);
        assert_eq!(keys(&map).last(), Some(&1));
        assert_eq!(map.get(&1), Some(&11));
    }
}

#[test]
fn removal_from_an_indexed_map_keeps_the_array_and_index_until_compaction() {
    let size = 64usize;
    let mut map: Map<usize, usize> = (0..size).map(|n| (n, n * 10)).collect();
    let slots = map.index.as_ref().unwrap().index.slots.as_ptr();
    // Removing up to half the entries rebuilds nothing: the array keeps
    // its length and the index its table.
    for key in (0..size).step_by(2) {
        assert_eq!(map.remove_key(&key), Some(key * 10));
        assert_eq!(map.remove_key(&key), None);
    }
    assert_eq!(map.entries.len(), size);
    assert_eq!(map.index.as_ref().unwrap().index.slots.as_ptr(), slots);
    let odd: Vec<_> = (1..size).step_by(2).collect();
    assert_eq!(keys(&map), odd);
    assert_eq!(map.len(), size / 2);
    for key in 0..size {
        let expected = (key % 2 == 1).then_some(key * 10);
        assert_eq!(map.get(&key).copied(), expected);
    }
    // Replacing a live value and inserting a removed key past tombstones.
    assert_eq!(map.insert(3, 33), Some(30));
    assert_eq!(map.insert(4, 44), None);
    assert_eq!(keys(&map).last(), Some(&4));
    assert_eq!(map.get(&4), Some(&44));
    // 32 tombstones and 33 live entries: one more removal compacts.
    assert_eq!(map.remove_key(&1), Some(10));
    assert_eq!(map.entries.len(), map.len());
    assert!(map.entries.iter().all(Option::is_some));
    assert_eq!(map.remove_key(&4), Some(44));
    assert_eq!(map.entries.len(), map.len() + 1);
    let rest: Vec<_> = (5..size).step_by(2).chain([3]).collect();
    let mut sorted = keys(&map);
    sorted.sort_unstable();
    let mut expected = rest.clone();
    expected.sort_unstable();
    assert_eq!(sorted, expected);
    for &key in &rest {
        assert!(map.get(&key).is_some(), "key {key}");
    }
}

#[test]
fn tombstones_never_outnumber_live_entries() {
    for size in [17usize, 40, 1000] {
        let mut map: Map<usize, usize> = (0..size).map(|n| (n, n)).collect();
        // Scrambled removal order, so compactions happen at many shapes.
        let order: Vec<usize> = (0..size).map(|n| (n * 7919) % size).collect();
        for (removed, &key) in order.iter().enumerate() {
            assert_eq!(map.remove_key(&key), Some(key), "size {size}");
            assert_eq!(map.len(), size - removed - 1);
            let tombstones = map.entries.iter().filter(|entry| entry.is_none()).count();
            assert!(
                tombstones <= map.len(),
                "size {size}: {tombstones} tombstones"
            );
            assert_eq!(map.index.is_none(), map.entries.len() <= SCAN_LIMIT);
            if map.index.is_none() {
                assert_eq!(tombstones, 0);
            }
        }
        assert!(map.is_empty());
        assert_eq!(map.iter().count(), 0);
        assert!(map.index.is_none());
        // The emptied map works as a new one.
        for n in 0..size {
            assert_eq!(map.insert(n, n + 1), None);
        }
        assert_eq!(keys(&map), (0..size).collect::<Vec<_>>());
    }
}

#[test]
fn clones_are_independent_copies() {
    let mut map: Map<u32, u32> = (0..64).map(|n| (n, n)).collect();
    let original = map.clone();
    map.insert(5, 500);
    map.insert(1000, 1);
    assert_eq!(original.get(&5), Some(&5));
    assert_eq!(original.get(&1000), None);
    assert_eq!(original.len(), 64);
    assert_eq!(map.len(), 65);
    assert_eq!(map.get(&1000), Some(&1));
}

#[test]
fn strided_and_text_keys_stay_findable_and_probe_short() {
    let mut map = Map::new();
    for n in 0..5000u64 {
        map.insert(n * 4096, n);
    }
    for n in 0..5000u64 {
        assert_eq!(map.get(&(n * 4096)), Some(&n));
    }
    assert_eq!(map.get(&1), None);
    let index = &map.index.as_ref().unwrap().index;
    // Probe length from each home slot: the keyed hash spreads strided keys.
    let mask = index.slots.len() - 1;
    let longest = (0..index.hashes.len())
        .map(|position| {
            let home = index.hashes[position] as usize & mask;
            let mut at = home;
            while index.slots[at] as usize != position + 1 {
                at = (at + 1) & mask;
            }
            (at + index.slots.len() - home) & mask
        })
        .max()
        .unwrap();
    assert!(longest < 64, "longest probe {longest}");
    let mut texts = Map::new();
    for n in 0..300 {
        texts.insert(format!("key-{n}"), n);
    }
    assert_eq!(texts.get("key-299"), Some(&299));
    assert_eq!(texts.get("key-300"), None);
}

#[test]
fn exact_hash_collisions_do_not_replace_distinct_keys() {
    #[derive(Clone, Eq, PartialEq)]
    struct Collision(u32);
    impl Hash for Collision {
        fn hash<H: Hasher>(&self, state: &mut H) {
            0.hash(state);
        }
    }

    let mut map = Map::from([(Collision(0), 0)]);
    for key in 1..32 {
        assert_eq!(map.insert(Collision(key), key), None);
    }
    let original = map.clone();
    assert_eq!(map.insert(Collision(20), 200), Some(20));
    *map.value_mut(&Collision(25)).unwrap() = 250;
    assert_eq!(original.len(), 32);
    assert_eq!(map.len(), 32);
    assert_eq!(original.get(&Collision(20)), Some(&20));
    assert_eq!(map.get(&Collision(20)), Some(&200));
    assert_eq!(original.get(&Collision(25)), Some(&25));
    assert_eq!(map.get(&Collision(25)), Some(&250));
    assert_eq!(map.get(&Collision(32)), None);
}

#[test]
fn the_index_exists_only_above_the_scan_limit() {
    let mut map = Map::new();
    for n in 0..SCAN_LIMIT {
        map.insert(n, n);
    }
    assert!(map.index.is_none());
    map.insert(SCAN_LIMIT, 0);
    assert!(map.index.is_some());
}

#[test]
fn a_literal_keeps_the_order_of_its_entries() {
    let mut map = Map::from_literal(vec![Some(("c", 1)), Some(("a", 2))]);
    map.insert("b", 3);
    assert_eq!(keys(&map), ["c", "a", "b"]);
    assert_eq!((map.len(), map.get("a")), (3, Some(&2)));
}
