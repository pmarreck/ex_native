// Map order `sorted`: iteration follows term order of the keys at every size,
// so the order does not depend on insertion order, hashing or the process.
// Entries live in an ordered tree. Keys provide their term order through
// `TermOrder`; the emitter generates it for each key type, and this template
// provides it for machine integers and atoms (static strings). No hashing is
// involved, so there is no secret to keep and nothing to flood.
use std::cmp::Ordering;
use std::collections::BTreeMap;

pub trait TermOrder {
    fn term_cmp(&self, other: &Self) -> Ordering;
}

impl TermOrder for i64 {
    fn term_cmp(&self, other: &Self) -> Ordering {
        self.cmp(other)
    }
}

impl TermOrder for &'static str {
    fn term_cmp(&self, other: &Self) -> Ordering {
        self.cmp(other)
    }
}

// Orders keys by TermOrder inside the tree.
#[derive(Clone)]
struct Ordered<K>(K);

impl<K: TermOrder> PartialEq for Ordered<K> {
    fn eq(&self, other: &Self) -> bool {
        self.0.term_cmp(&other.0) == Ordering::Equal
    }
}
impl<K: TermOrder> Eq for Ordered<K> {}
impl<K: TermOrder> PartialOrd for Ordered<K> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl<K: TermOrder> Ord for Ordered<K> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.0.term_cmp(&other.0)
    }
}

#[derive(Clone)]
pub struct Map<K, V> {
    entries: BTreeMap<Ordered<K>, V>,
}

impl<K: TermOrder, V> Map<K, V> {
    pub fn new() -> Self {
        Self {
            entries: BTreeMap::new(),
        }
    }

    pub fn with_capacity(_capacity: usize) -> Self {
        Self::new()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = (&K, &V)> {
        self.entries.iter().map(|(key, value)| (&key.0, value))
    }

    pub fn get(&self, key: &K) -> Option<&V>
    where
        K: Clone,
    {
        self.entries.get(&Ordered(key.clone()))
    }
}

impl<K: Clone + TermOrder, V: Clone> Map<K, V> {
    pub fn insert(&mut self, key: K, value: V) -> Option<V> {
        self.entries.insert(Ordered(key), value)
    }

    pub fn get_mut(&mut self, key: &K) -> Option<&mut V> {
        self.entries.get_mut(&Ordered(key.clone()))
    }

    pub fn remove(&mut self, key: &K) -> Option<V> {
        self.entries.remove(&Ordered(key.clone()))
    }
}

impl<K: Clone + TermOrder, V: Clone, const N: usize> From<[(K, V); N]> for Map<K, V> {
    fn from(entries: [(K, V); N]) -> Self {
        entries.into_iter().collect()
    }
}

impl<K: Clone + TermOrder, V: Clone> FromIterator<(K, V)> for Map<K, V> {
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
    fn iteration_is_in_term_order_at_every_size() {
        for size in [0usize, 1, 2, 3, 16, 17, 100, 1000] {
            // Scrambled insertion order.
            let map: Map<i64, usize> = (0..size)
                .map(|n| {
                    (
                        (n as i64).wrapping_mul(0x9E37_79B9_7F4A_7C15u64 as i64) >> 20,
                        n,
                    )
                })
                .collect();
            let keys: Vec<i64> = map.iter().map(|(key, _)| *key).collect();
            assert!(keys.windows(2).all(|pair| pair[0] < pair[1]), "size {size}");
            assert_eq!(map.len(), size);
        }
    }

    #[test]
    fn atoms_sort_by_name_and_values_replace() {
        let mut map = Map::from([("west", 4), ("north", 1), ("east", 2)]);
        assert_eq!(
            map.iter().map(|(key, _)| *key).collect::<Vec<_>>(),
            ["east", "north", "west"]
        );
        assert_eq!(map.insert("north", 10), Some(1));
        *map.get_mut(&"east").unwrap() = 20;
        assert_eq!(map.get(&"north"), Some(&10));
        assert_eq!(map.get(&"east"), Some(&20));
        assert_eq!(map.get(&"south"), None);
        let copy = map.clone();
        map.insert("south", 3);
        assert_eq!(copy.len(), 3);
        assert_eq!(map.len(), 4);
    }

    #[test]
    fn insertion_order_does_not_change_iteration() {
        let forward: Map<i64, i64> = (0..50).map(|n| (n, n)).collect();
        let backward: Map<i64, i64> = (0..50).rev().map(|n| (n, n)).collect();
        assert_eq!(
            forward.iter().map(|(key, _)| *key).collect::<Vec<_>>(),
            backward.iter().map(|(key, _)| *key).collect::<Vec<_>>()
        );
    }
}
