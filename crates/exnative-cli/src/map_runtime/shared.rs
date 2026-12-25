//! Large maps that change while something else still uses them.

use super::*;
use std::hash::Hasher;

// A key whose hash many others have too.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Key(u32);

impl Hash for Key {
    fn hash<H: Hasher>(&self, state: &mut H) {
        // One key in four shares one of three hashes.
        let own = if self.0.is_multiple_of(4) {
            self.0 % 3
        } else {
            self.0
        };
        own.hash(state);
    }
}

struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % limit
    }
}

type Entry = (Key, String);

fn positions(node: &Positions) -> usize {
    match node {
        Positions::Empty => 0,
        Positions::One { .. } => 1,
        Positions::Same(positions) => positions.len(),
        Positions::Branch(nodes) => nodes.iter().map(positions).sum(),
    }
}

fn check(map: &Map<Key, String>, wanted: &[Entry], keys: usize) {
    assert_eq!(map.len(), wanted.len());
    assert_eq!(map.is_empty(), wanted.is_empty());
    let seen = map.iter().map(|(key, value)| (key.clone(), value.clone()));
    assert!(
        seen.eq(wanted.iter().cloned()),
        "the entries or their order differ"
    );
    for key in (0..keys as u32).map(Key) {
        let value = wanted
            .iter()
            .find(|entry| entry.0 == key)
            .map(|entry| &entry.1);
        assert_eq!(map.get(&key), value);
    }
    if let Some(parts) = &map.parts {
        assert!(map.entries.is_empty() && map.index.is_none());
        assert!(parts.used <= 2 * map.len(), "too many gaps");
        let found = positions(&parts.positions);
        assert_eq!(found, map.len(), "each entry has one position");
    }
}

fn change(
    map: &mut Map<Key, String>,
    wanted: &mut Vec<Entry>,
    random: &mut Random,
    keys: usize,
    grow: usize,
) {
    let key = Key(random.below(keys) as u32);
    let held = wanted.iter().position(|entry| entry.0 == key);
    let value = format!("value {}", random.below(1000));
    match random.below(10) {
        0 => {
            let stored = map.value_mut(&key);
            assert_eq!(stored.is_some(), held.is_some());
            if let (Some(stored), Some(at)) = (stored, held) {
                stored.push('!');
                wanted[at].1.push('!');
            }
        }
        action if action <= grow => {
            let replaced = map.insert(key.clone(), value.clone());
            match held {
                Some(at) => {
                    assert_eq!(replaced, Some(std::mem::replace(&mut wanted[at].1, value)))
                }
                None => {
                    assert_eq!(replaced, None);
                    wanted.push((key, value));
                }
            }
        }
        _ => assert_eq!(map.remove_key(&key), held.map(|at| wanted.remove(at).1)),
    }
}

#[test]
fn random_changes_agree_with_a_list_for_every_version() {
    let (mut in_parts, mut both) = (0, 0);
    for seed in 0..24 {
        let mut random = Random(seed);
        let keys = [30, 150, 600][seed as usize % 3];
        let mut versions = vec![(ExnShared::new(Map::new()), Vec::new())];
        for step in 0..1500 {
            // Grows in the first half, and shrinks in the second.
            let grow = if step < 750 { 8 } else { 2 };
            let at = random.below(versions.len());
            let (mut map, mut wanted) = if random.below(3) == 0 {
                versions.swap_remove(at)
            } else {
                versions[at].clone()
            };
            for _ in 0..=random.below(4) {
                change(
                    ExnShared::make_mut(&mut map),
                    &mut wanted,
                    &mut random,
                    keys,
                    grow,
                );
            }
            in_parts += usize::from(map.parts.is_some());
            versions.push((map, wanted));
            if versions.len() > 6 {
                versions.swap_remove(random.below(6));
            }
            if step % 50 == 0 {
                for (map, wanted) in &versions {
                    check(map, wanted, keys);
                    both += usize::from(
                        map.index
                            .as_ref()
                            .is_some_and(|index| index.parts.get().is_some()),
                    );
                }
            }
        }
    }
    assert!(
        in_parts > 1000 && both > 0,
        "{in_parts} in parts, {both} flat with parts"
    );
}

fn large(size: u32) -> Map<u32, u32> {
    (0..size).map(|key| (key, key)).collect()
}

// The second copy of a large map is in parts.
fn in_parts(size: u32) -> Map<u32, u32> {
    let map = large(size);
    let _whole = map.clone();
    map.clone()
}

#[test]
fn the_first_copy_of_a_large_map_is_whole() {
    let map = large(1000);
    let mut whole = map.clone();
    assert!(whole.index.is_some() && whole.parts.is_none());
    let flat = map.index.as_ref().expect("the map is flat");
    assert!(flat.parts.get().is_none(), "no parts were made");
    // Neither of the two is copied whole again.
    assert!(map.clone().parts.is_some());
    whole.insert(0, 1);
    assert!(whole.clone().parts.is_some());
    assert_eq!((map.get(&0), whole.get(&0)), (Some(&0), Some(&1)));
}

#[test]
fn growth_or_removals_pay_for_another_whole_copy() {
    let mut grown = large(1000).clone();
    for key in 1000..2100 {
        grown.insert(key, key);
    }
    assert!(grown.clone().parts.is_none());
    assert!(grown.clone().parts.is_some());
    let mut shrunk = large(1000).clone();
    for key in 0..501 {
        shrunk.remove_key(&key);
    }
    assert!(shrunk.clone().parts.is_none());
    assert!(shrunk.clone().parts.is_some());
}

#[test]
fn only_a_large_map_that_is_shared_has_parts() {
    let limit = LONGEST_COPIED as u32;
    assert!(in_parts(limit).parts.is_none());
    let mut map = ExnShared::new(large(limit + 1).clone());
    ExnShared::make_mut(&mut map).insert(0, 5);
    assert!(map.parts.is_none(), "it has one owner");
    let old = map.clone();
    ExnShared::make_mut(&mut map).insert(0, 6);
    assert!(map.parts.is_some());
    assert!(old.parts.is_none());
    assert_eq!((old.get(&0), map.get(&0)), (Some(&5), Some(&6)));
}

#[test]
fn a_flat_map_is_put_in_parts_once() {
    let mut map = large(1000).clone();
    let made = |map: &Map<u32, u32>| {
        let index = map.index.as_ref().expect("the map is flat");
        std::ptr::from_ref(index.parts.get().expect("it has parts"))
    };
    let copies = [map.clone(), map.clone()];
    let first = made(&map);
    assert_eq!(copies.len(), 2);
    let _another = map.clone();
    assert_eq!(made(&map), first);
    // It goes on with these parts when it changes, instead of dropping them.
    map.insert(1000, 1);
    assert!(map.parts.is_some());
    assert_eq!((map.len(), copies[0].len()), (1001, 1000));
}

// The nodes of each tree that only one of two values uses.
fn own_nodes(old: &Parts<u32, u32>, new: &Parts<u32, u32>) -> usize {
    fn entries(old: &Entries<u32, u32>, new: &Entries<u32, u32>) -> usize {
        match (old, new) {
            (Entries::Branch(a), Entries::Branch(b)) if ExnShared::ptr_eq(a, b) => 0,
            (Entries::Branch(a), Entries::Branch(b)) => {
                1 + a
                    .iter()
                    .zip(b.iter())
                    .map(|(a, b)| entries(a, b))
                    .sum::<usize>()
            }
            (_, Entries::Branch(_)) => 1,
            _ => 0,
        }
    }
    fn positions(old: &Positions, new: &Positions) -> usize {
        match (old, new) {
            (Positions::Branch(a), Positions::Branch(b)) if ExnShared::ptr_eq(a, b) => 0,
            (Positions::Branch(a), Positions::Branch(b)) => {
                1 + a
                    .iter()
                    .zip(b.iter())
                    .map(|(a, b)| positions(a, b))
                    .sum::<usize>()
            }
            (_, Positions::Branch(_)) => 1,
            _ => 0,
        }
    }
    entries(&old.entries, &new.entries) + positions(&old.positions, &new.positions)
}

#[test]
fn a_change_copies_a_logarithmic_number_of_nodes() {
    for size in [100, 1_000, 10_000, 100_000] {
        let old = in_parts(size);
        // The logarithm to base 8, rounded up.
        let levels = ((size - 1).ilog2() + 1).div_ceil(3) as usize;
        for change in 0..3 {
            let mut new = old.clone();
            match change {
                0 => assert!(new.insert(size, 0).is_none()),
                1 => assert!(new.insert(size / 2, 0).is_some()),
                _ => assert!(new.remove_key(&(size / 3)).is_some()),
            }
            let (Some(old), Some(new)) = (&old.parts, &new.parts) else {
                panic!("both are in parts");
            };
            let copied = own_nodes(old, new);
            // Hashes are not spread evenly, so a few paths are longer.
            assert!(
                copied <= 2 * levels + 6,
                "{copied} nodes for {size} entries"
            );
        }
    }
}

#[test]
fn keys_that_are_gone_leave_no_nodes_behind() {
    let mut map = in_parts(200);
    for key in 200..20_000 {
        map.insert(key, key);
        map.remove_key(&(key - 200));
    }
    fn count(node: &Positions) -> usize {
        match node {
            Positions::Branch(nodes) => 1 + nodes.iter().map(count).sum::<usize>(),
            _ => 0,
        }
    }
    let parts = map.parts.as_ref().expect("the map is large");
    assert!(count(&parts.positions) < 200);
    assert!(parts.used <= 400);
}
