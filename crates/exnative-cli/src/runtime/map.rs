// A map is a dense array of entries in insertion order, plus, once the map is
// large enough, a hash index from keys to positions in that array (the shape of
// an indexmap). Iteration walks the array, so it follows insertion order at
// every size; replacing the value of an existing key keeps its position. The
// order is a property of this representation, not a documented guarantee.
//
// Maps of at most SCAN_LIMIT entries have no index and are searched by
// equality, which is invisible apart from speed. Larger maps hash every key
// with SipHash-1-3 keyed by a secret drawn once per process, so a client that
// controls map keys (request parameters, decoded documents, headers) cannot
// choose keys that collide. Every key type goes through the same keyed PRF: the
// index never shows its order, but it must still resist flooding.
//
// Removal from an indexed map leaves a tombstone in the array, which keeps
// every other entry's position and so the index, and compacts the array and
// rebuilds the index once tombstones outnumber live entries. Each compaction
// costs time linear in the array, which the removals since the last one have
// paid for, so removal from a uniquely owned map is amortized constant time,
// and iteration never walks more than twice the live entries. A map below the
// index's size shifts its later entries down instead and never holds a
// tombstone. A removed key inserted again goes to the end in both cases.
//
// Copying: a shared map that is updated is copied whole (Rc::make_mut), which
// costs time linear in its size. Updating a uniquely owned map does not copy.
use std::borrow::Borrow;
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hash};
use std::sync::OnceLock;

const SCAN_LIMIT: usize = 16;

//
// The secret source is a seam for tests: production draws a random secret, but
// a test build uses a fixed one (the standard hasher with zero keys), so that
// every statistical assertion about spread and probe lengths is reproducible
// instead of depending on the draw.
#[cfg(not(test))]
type Secret = RandomState;

// The production source of the secret: std's RandomState draws random keys for
// every instance, which is its documented contract.
fn production_secret() -> RandomState {
    RandomState::new()
}

#[cfg(not(test))]
fn new_secret() -> Secret {
    production_secret()
}

#[cfg(test)]
type Secret = std::hash::BuildHasherDefault<std::hash::DefaultHasher>;

#[cfg(test)]
fn new_secret() -> Secret {
    Secret::default()
}

fn hasher_state() -> &'static Secret {
    static STATE: OnceLock<Secret> = OnceLock::new();
    STATE.get_or_init(new_secret)
}

#[inline]
fn key_hash<Q: Hash + ?Sized>(key: &Q) -> u64 {
    hasher_state().hash_one(key)
}

#[derive(Clone)]
pub struct Map<K, V> {
    // A removed entry of an indexed map is None until the next compaction.
    entries: Vec<Option<(K, V)>>,
    live: usize,
    index: Option<Index>,
}

// Open addressing with linear probing. A slot holds one more than the position
// of an entry, so zero marks an empty slot. `hashes` is parallel to the entries
// so that growing the table never rehashes keys.
#[derive(Clone)]
struct Index {
    slots: Vec<u32>,
    hashes: Vec<u64>,
}

impl Index {
    fn with_entries(hashes: Vec<u64>) -> Self {
        let mut index = Self {
            slots: vec![0; (hashes.len() * 2).next_power_of_two().max(32)],
            hashes: Vec::new(),
        };
        index.hashes = hashes;
        index.rebuild();
        index
    }

    fn rebuild(&mut self) {
        self.slots.iter_mut().for_each(|slot| *slot = 0);
        for position in 0..self.hashes.len() {
            self.place(position);
        }
    }

    fn place(&mut self, position: usize) {
        let mask = self.slots.len() - 1;
        let mut at = self.hashes[position] as usize & mask;
        while self.slots[at] != 0 {
            at = (at + 1) & mask;
        }
        self.slots[at] = u32::try_from(position + 1).unwrap_or_else(|_| std::process::abort());
    }

    fn push(&mut self, hash: u64) {
        self.hashes.push(hash);
        if self.hashes.len() * 2 > self.slots.len() {
            self.slots.resize(self.slots.len() * 2, 0);
            self.rebuild();
        } else {
            self.place(self.hashes.len() - 1);
        }
    }

    // A slot whose entry was removed still points at its tombstone, so probes
    // continue past it and it never matches.
    fn find<K, V, Q: Eq + ?Sized>(
        &self,
        entries: &[Option<(K, V)>],
        hash: u64,
        key: &Q,
    ) -> Option<usize>
    where
        K: Borrow<Q>,
    {
        let mask = self.slots.len() - 1;
        let mut at = hash as usize & mask;
        loop {
            let slot = self.slots[at];
            if slot == 0 {
                return None;
            }
            let position = slot as usize - 1;
            if self.hashes[position] == hash
                && matches!(&entries[position], Some((candidate, _)) if candidate.borrow() == key)
            {
                return Some(position);
            }
            at = (at + 1) & mask;
        }
    }
}

impl<K, V> Map<K, V> {
    pub fn new() -> Self {
        Self::with_capacity(0)
    }

    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            entries: Vec::with_capacity(capacity),
            live: 0,
            index: None,
        }
    }

    pub fn len(&self) -> usize {
        self.live
    }

    pub fn is_empty(&self) -> bool {
        self.live == 0
    }

    pub fn iter(&self) -> impl Iterator<Item = (&K, &V)> {
        self.entries
            .iter()
            .filter_map(|entry| entry.as_ref().map(|(key, value)| (key, value)))
    }

    fn position<Q: Eq + Hash + ?Sized>(&self, key: &Q) -> Option<usize>
    where
        K: Borrow<Q>,
    {
        match &self.index {
            None => self.entries.iter().position(
                |entry| matches!(entry, Some((candidate, _)) if candidate.borrow() == key),
            ),
            Some(index) => index.find(&self.entries, key_hash(key), key),
        }
    }

    pub fn get<Q: Eq + Hash + ?Sized>(&self, key: &Q) -> Option<&V>
    where
        K: Borrow<Q>,
    {
        let position = self.position(key)?;
        self.entries[position].as_ref().map(|(_, value)| value)
    }
}

impl<K: Clone + Eq + Hash, V: Clone> Map<K, V> {
    pub fn insert(&mut self, key: K, value: V) -> Option<V> {
        let hash = match &self.index {
            None => {
                if let Some((_, stored)) = self
                    .entries
                    .iter_mut()
                    .flatten()
                    .find(|(candidate, _)| *candidate == key)
                {
                    return Some(std::mem::replace(stored, value));
                }
                self.entries.push(Some((key, value)));
                self.live += 1;
                // Without an index the array holds no tombstones.
                if self.entries.len() > SCAN_LIMIT {
                    self.index = Some(Index::with_entries(self.hashes()));
                }
                return None;
            }
            Some(index) => {
                let hash = key_hash(&key);
                if let Some(position) = index.find(&self.entries, hash, &key) {
                    let (_, stored) = self.entries[position].as_mut()?;
                    return Some(std::mem::replace(stored, value));
                }
                hash
            }
        };
        self.entries.push(Some((key, value)));
        self.live += 1;
        if let Some(index) = &mut self.index {
            index.push(hash);
        }
        None
    }

    pub fn get_mut<Q: Eq + Hash + ?Sized>(&mut self, key: &Q) -> Option<&mut V>
    where
        K: Borrow<Q>,
    {
        let position = self.position(key)?;
        self.entries[position].as_mut().map(|(_, value)| value)
    }

    pub fn remove<Q: Eq + Hash + ?Sized>(&mut self, key: &Q) -> Option<V>
    where
        K: Borrow<Q>,
    {
        let position = self.position(key)?;
        let (_, value) = self.entries[position].take()?;
        self.live -= 1;
        if self.index.is_none() {
            self.entries.remove(position);
        } else if self.entries.len() - self.live > self.live {
            self.compact();
        }
        Some(value)
    }

    // Drops the tombstones and rebuilds the index for the live entries, or
    // drops it when they fit below the scan limit.
    fn compact(&mut self) {
        self.entries.retain(Option::is_some);
        self.index = (self.entries.len() > SCAN_LIMIT).then(|| Index::with_entries(self.hashes()));
    }

    fn hashes(&self) -> Vec<u64> {
        self.entries
            .iter()
            .map(|entry| entry.as_ref().map_or(0, |(key, _)| key_hash(key)))
            .collect()
    }
}

impl<K: Clone + Eq + Hash, V: Clone, const N: usize> From<[(K, V); N]> for Map<K, V> {
    fn from(entries: [(K, V); N]) -> Self {
        let mut map = Self::with_capacity(N);
        for (key, value) in entries {
            map.insert(key, value);
        }
        map
    }
}

impl<K: Clone + Eq + Hash, V: Clone> FromIterator<(K, V)> for Map<K, V> {
    fn from_iter<I: IntoIterator<Item = (K, V)>>(entries: I) -> Self {
        let entries = entries.into_iter();
        let mut map = Self::with_capacity(entries.size_hint().0);
        for (key, value) in entries {
            map.insert(key, value);
        }
        map
    }
}

#[cfg(test)]
mod tests {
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
            *map.get_mut(&3).unwrap() = 77;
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
            assert_eq!(map.remove(&1), Some(10));
            assert_eq!(map.remove(&1), None);
            assert_eq!(map.remove(&size), None);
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
        let slots = map.index.as_ref().unwrap().slots.as_ptr();
        // Removing up to half the entries rebuilds nothing: the array keeps
        // its length and the index its table.
        for key in (0..size).step_by(2) {
            assert_eq!(map.remove(&key), Some(key * 10));
            assert_eq!(map.remove(&key), None);
        }
        assert_eq!(map.entries.len(), size);
        assert_eq!(map.index.as_ref().unwrap().slots.as_ptr(), slots);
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
        assert_eq!(map.remove(&1), Some(10));
        assert_eq!(map.entries.len(), map.len());
        assert!(map.entries.iter().all(Option::is_some));
        assert_eq!(map.remove(&4), Some(44));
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
                assert_eq!(map.remove(&key), Some(key), "size {size}");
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
        let index = map.index.as_ref().unwrap();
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
        *map.get_mut(&Collision(25)).unwrap() = 250;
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
}
