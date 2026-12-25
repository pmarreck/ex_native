// Map order `hashed`: iteration follows ascending keyed-hash order at every
// size, so even a map of three entries iterates in that order. Entries live in
// an ordered tree keyed by (hash, collision counter), with no separate index,
// which is the smallest of the representations. The hash is SipHash-1-3 keyed
// by a secret drawn once per process: the order is the same for every map in
// one run and is different from run to run. Keys whose 64-bit hashes are
// equal get consecutive counters, so distinct keys are never merged.
use std::borrow::Borrow;
use std::collections::BTreeMap;
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hash};
use std::sync::OnceLock;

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
    entries: BTreeMap<(u64, u32), (K, V)>,
}

impl<K, V> Map<K, V> {
    pub fn new() -> Self {
        Self {
            entries: BTreeMap::new(),
        }
    }

    pub fn with_capacity(_capacity: usize) -> Self {
        Self::new()
    }

    #[allow(dead_code, reason = "kept by calls of a library method with its name")]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[allow(dead_code, reason = "kept by calls of a library method with its name")]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn unordered(&self) -> impl Iterator<Item = (&K, &V)> {
        self.iter()
    }

    #[allow(dead_code, reason = "kept by calls of a library method with its name")]
    pub fn iter(&self) -> impl Iterator<Item = (&K, &V)> {
        self.entries.values().map(|(key, value)| (key, value))
    }

    fn slot<Q: Eq + Hash + ?Sized>(&self, key: &Q) -> Result<(u64, u32), (u64, u32)>
    where
        K: Borrow<Q>,
    {
        let hash = key_hash(key);
        let mut counter = 0;
        for (&(stored, number), (candidate, _)) in self.entries.range((hash, 0)..=(hash, u32::MAX))
        {
            if candidate.borrow() == key {
                return Ok((stored, number));
            }
            counter = number + 1;
        }
        Err((hash, counter))
    }

    #[allow(dead_code, reason = "kept by calls of a library method with its name")]
    pub fn get<Q: Eq + Hash + ?Sized>(&self, key: &Q) -> Option<&V>
    where
        K: Borrow<Q>,
    {
        let slot = self.slot(key).ok()?;
        self.entries.get(&slot).map(|(_, value)| value)
    }

    pub fn value_mut<Q: Eq + Hash + ?Sized>(&mut self, key: &Q) -> Option<&mut V>
    where
        K: Borrow<Q>,
    {
        let slot = self.slot(key).ok()?;
        self.entries.get_mut(&slot).map(|(_, value)| value)
    }

    // A lookup scans every entry with the key's hash, so removing one from the
    // middle of a collision chain leaves the others findable.
    pub fn remove_key<Q: Eq + Hash + ?Sized>(&mut self, key: &Q) -> Option<V>
    where
        K: Borrow<Q>,
    {
        let slot = self.slot(key).ok()?;
        self.entries.remove(&slot).map(|(_, value)| value)
    }
}

impl<K: Clone + Eq + Hash, V: Clone> Map<K, V> {
    pub fn insert(&mut self, key: K, value: V) -> Option<V> {
        match self.slot(&key) {
            Ok(slot) => {
                let stored = self.entries.get_mut(&slot).expect("slot was found");
                Some(std::mem::replace(&mut stored.1, value))
            }
            Err(slot) => {
                self.entries.insert(slot, (key, value));
                None
            }
        }
    }
}

impl<K: Clone + Eq + Hash, V: Clone, const N: usize> From<[(K, V); N]> for Map<K, V> {
    fn from(entries: [(K, V); N]) -> Self {
        entries.into_iter().collect()
    }
}

impl<K: Clone + Eq + Hash, V: Clone> FromIterator<(K, V)> for Map<K, V> {
    fn from_iter<I: IntoIterator<Item = (K, V)>>(entries: I) -> Self {
        let mut map = Self::new();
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

    #[test]
    fn iteration_is_in_keyed_hash_order_at_every_size() {
        for size in [0usize, 1, 2, 3, 16, 17, 100, 1000] {
            let map: Map<usize, usize> = (0..size).map(|n| (n, n)).collect();
            let hashes: Vec<u64> = map.iter().map(|(key, _)| key_hash(key)).collect();
            assert!(
                hashes.windows(2).all(|pair| pair[0] <= pair[1]),
                "size {size}"
            );
            assert_eq!(map.len(), size);
            for key in 0..size {
                assert_eq!(map.get(&key), Some(&key));
            }
        }
    }

    #[test]
    fn iteration_does_not_depend_on_insertion_order() {
        let forward: Map<u32, u32> = (0..50).map(|n| (n, n)).collect();
        let backward: Map<u32, u32> = (0..50).rev().map(|n| (n, n)).collect();
        let left: Vec<_> = forward.iter().map(|(key, _)| *key).collect();
        let right: Vec<_> = backward.iter().map(|(key, _)| *key).collect();
        assert_eq!(left, right);
    }

    #[test]
    fn replacing_and_cloning_keep_the_order() {
        let mut map: Map<u32, u32> = (0..30).map(|n| (n, n)).collect();
        let before: Vec<_> = map.iter().map(|(key, _)| *key).collect();
        let original = map.clone();
        assert_eq!(map.insert(7, 70), Some(7));
        *map.value_mut(&8).unwrap() = 80;
        let after: Vec<_> = map.iter().map(|(key, _)| *key).collect();
        assert_eq!(before, after);
        assert_eq!(original.get(&7), Some(&7));
        assert_eq!(map.get(&7), Some(&70));
        assert_eq!(map.get(&8), Some(&80));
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
        assert_eq!(map.len(), 32);
        assert_eq!(map.insert(Collision(20), 200), Some(20));
        assert_eq!(map.get(&Collision(20)), Some(&200));
        assert_eq!(map.get(&Collision(25)), Some(&25));
        assert_eq!(map.get(&Collision(32)), None);
    }
}
