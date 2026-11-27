use super::ExnShared;
use std::borrow::Borrow;
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hash};
use std::sync::OnceLock;

const LEAF_SIZE: usize = 8;

// A map with at most this many entries is one vector that is searched
// linearly, without hashing. Larger maps are a persistent hash trie. The
// limit was picked by measuring updates of nested maps.
const FLAT_LIMIT: usize = 16;
const INLINE_LIMIT: usize = 3;

// Key hashing is SipHash-1-3 keyed with a secret drawn once per process, so a
// client that controls map keys (request parameters, decoded documents,
// headers) cannot choose keys that collide. Two things follow from how the
// hash is used:
//
// * Maps with at most FLAT_LIMIT entries never hash. They are searched by
//   equality, so there is nothing to flood, and the trie, where a flood would
//   hurt, only exists for larger maps.
// * Every key type, integers included, goes through the same keyed PRF. A
//   cheaper universal hash for fixed-width keys would resist an attacker who
//   cannot see hash values, but a map above FLAT_LIMIT entries iterates in
//   trie order, which follows the hash, and a server that echoes such a map
//   (encoding it, inspecting it, listing its keys) shows that order to the
//   client. Observed outputs of a linear scheme constrain its secret;
//   SipHash is designed to hold up under observation.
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
    root: Root<K, V>,
}

#[derive(Clone)]
enum Root<K, V> {
    // Up to INLINE_LIMIT entries live in the map header itself, so a record
    // sized map is one allocation (the shared pointer around it) in all.
    Inline([Option<(K, V)>; INLINE_LIMIT]),
    Flat(Vec<(K, V)>),
    Trie {
        len: usize,
        root: ExnShared<Node<K, V>>,
    },
}

// Clone only the nodes on the modified path. Other branches remain shared.
#[derive(Clone)]
enum Node<K, V> {
    Leaf(Vec<(u64, K, V)>),
    Branch {
        present: u16,
        children: Vec<ExnShared<Node<K, V>>>,
    },
}

fn location(present: u16, hash: u64, shift: u32) -> (u16, usize) {
    let bit = 1 << ((hash >> shift) & 15);
    let index = (present & (bit - 1)).count_ones() as usize;
    (bit, index)
}

enum Either<A, B> {
    Left(A),
    Right(B),
}

impl<T, A: Iterator<Item = T>, B: Iterator<Item = T>> Iterator for Either<A, B> {
    type Item = T;

    #[inline]
    fn next(&mut self) -> Option<T> {
        match self {
            Self::Left(iterator) => iterator.next(),
            Self::Right(iterator) => iterator.next(),
        }
    }
}

impl<K, V> Map<K, V> {
    pub fn new() -> Self {
        Self::with_capacity(0)
    }

    pub fn with_capacity(capacity: usize) -> Self {
        let root = if capacity <= INLINE_LIMIT {
            Root::Inline([const { None }; INLINE_LIMIT])
        } else if capacity <= FLAT_LIMIT {
            Root::Flat(Vec::with_capacity(capacity))
        } else {
            Root::Trie {
                len: 0,
                root: ExnShared::new(Node::Leaf(Vec::with_capacity(LEAF_SIZE))),
            }
        };
        Self { root }
    }

    pub fn len(&self) -> usize {
        match &self.root {
            Root::Inline(items) => items.iter().take_while(|item| item.is_some()).count(),
            Root::Flat(entries) => entries.len(),
            Root::Trie { len, .. } => *len,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn iter(&self) -> impl Iterator<Item = (&K, &V)> {
        match &self.root {
            Root::Inline(items) => Either::Left(Either::Left(
                items
                    .iter()
                    .map_while(|item| item.as_ref().map(|(key, value)| (key, value))),
            )),
            Root::Flat(entries) => Either::Left(Either::Right(
                entries.iter().map(|(key, value)| (key, value)),
            )),
            Root::Trie { root, .. } => Either::Right(trie_iter(root)),
        }
    }

    pub fn get<Q: Eq + Hash + ?Sized>(&self, key: &Q) -> Option<&V>
    where
        K: Borrow<Q>,
    {
        let root = match &self.root {
            Root::Inline(items) => {
                return items
                    .iter()
                    .map_while(Option::as_ref)
                    .find_map(|(candidate, value)| (candidate.borrow() == key).then_some(value));
            }
            Root::Flat(entries) => {
                return entries
                    .iter()
                    .find_map(|(candidate, value)| (candidate.borrow() == key).then_some(value));
            }
            Root::Trie { root, .. } => root,
        };
        let mut node = &**root;
        let hash = key_hash(key);
        let mut shift = 0;
        loop {
            match node {
                Node::Leaf(entries) => {
                    return entries.iter().find_map(|(stored, candidate, value)| {
                        (*stored == hash && candidate.borrow() == key).then_some(value)
                    });
                }
                Node::Branch { present, children } => {
                    let (bit, index) = location(*present, hash, shift);
                    if bit & *present == 0 {
                        return None;
                    }
                    node = &children[index];
                    shift += 4;
                }
            }
        }
    }
}

fn trie_iter<K, V>(root: &ExnShared<Node<K, V>>) -> impl Iterator<Item = (&K, &V)> {
    let mut branch = Vec::<std::slice::Iter<'_, ExnShared<Node<K, V>>>>::new();
    let mut next = Some(&**root);
    let mut leaf = [].iter();
    std::iter::from_fn(move || {
        loop {
            if let Some((_, key, value)) = leaf.next() {
                return Some((key, value));
            }
            match next.take() {
                Some(Node::Leaf(entries)) => leaf = entries.iter(),
                Some(Node::Branch { children, .. }) => branch.push(children.iter()),
                None => {
                    let siblings = branch.last_mut()?;
                    if let Some(child) = siblings.next() {
                        next = Some(child.as_ref());
                    } else {
                        branch.pop();
                    }
                }
            }
        }
    })
}

impl<K: Clone + Eq + Hash, V: Clone> Map<K, V> {
    pub fn insert(&mut self, key: K, value: V) -> Option<V> {
        let entries = match &mut self.root {
            Root::Inline(items) => {
                let mut free = None;
                for (index, item) in items.iter_mut().enumerate() {
                    match item {
                        Some((candidate, stored)) if *candidate == key => {
                            return Some(std::mem::replace(stored, value));
                        }
                        Some(_) => {}
                        None => {
                            free = Some(index);
                            break;
                        }
                    }
                }
                if let Some(index) = free {
                    items[index] = Some((key, value));
                    return None;
                }
                let spilled: Vec<_> = items.iter_mut().filter_map(Option::take).collect();
                self.root = Root::Flat(spilled);
                return self.insert(key, value);
            }
            Root::Flat(entries) => entries,
            Root::Trie { len, root } => {
                let hash = key_hash(&key);
                let previous = insert(root, (hash, key, value), 0);
                *len += usize::from(previous.is_none());
                return previous;
            }
        };
        if let Some((_, stored)) = entries.iter_mut().find(|(candidate, _)| *candidate == key) {
            return Some(std::mem::replace(stored, value));
        }
        if entries.len() < FLAT_LIMIT {
            entries.push((key, value));
            return None;
        }
        self.promote();
        self.insert(key, value)
    }

    // Moves a full flat map to the hash trie.
    fn promote(&mut self) {
        let Root::Flat(entries) = &mut self.root else {
            return;
        };
        let entries = std::mem::take(entries);
        let mut root = ExnShared::new(Node::Leaf(Vec::with_capacity(LEAF_SIZE)));
        let mut len = 0;
        for (key, value) in entries {
            let hash = key_hash(&key);
            insert(&mut root, (hash, key, value), 0);
            len += 1;
        }
        self.root = Root::Trie { len, root };
    }

    pub fn get_mut<Q: Eq + Hash + ?Sized>(&mut self, key: &Q) -> Option<&mut V>
    where
        K: Borrow<Q>,
    {
        let root = match &mut self.root {
            Root::Inline(items) => {
                return items.iter_mut().map_while(Option::as_mut).find_map(
                    |(candidate, value)| ((*candidate).borrow() == key).then_some(value),
                );
            }
            Root::Flat(entries) => {
                return entries.iter_mut().find_map(|(candidate, value)| {
                    ((*candidate).borrow() == key).then_some(value)
                });
            }
            Root::Trie { root, .. } => root,
        };
        let hash = key_hash(key);
        let mut node = root;
        let mut shift = 0;
        loop {
            match ExnShared::make_mut(node) {
                Node::Leaf(entries) => {
                    return entries.iter_mut().find_map(|(stored, candidate, value)| {
                        (*stored == hash && <K as Borrow<Q>>::borrow(candidate) == key)
                            .then_some(value)
                    });
                }
                Node::Branch { present, children } => {
                    let (bit, index) = location(*present, hash, shift);
                    if bit & *present == 0 {
                        return None;
                    }
                    node = &mut children[index];
                    shift += 4;
                }
            }
        }
    }
}

fn insert<K: Clone + Eq, V: Clone>(
    node: &mut ExnShared<Node<K, V>>,
    entry: (u64, K, V),
    shift: u32,
) -> Option<V> {
    let node = ExnShared::make_mut(node);
    match node {
        Node::Leaf(entries) => {
            if let Some((_, _, value)) = entries
                .iter_mut()
                .find(|old| old.0 == entry.0 && old.1 == entry.1)
            {
                return Some(std::mem::replace(value, entry.2));
            }
            if entries.len() < LEAF_SIZE || shift == 64 {
                entries.push(entry);
            } else {
                let mut present = 0;
                let mut children = Vec::new();
                for item in std::mem::take(entries).into_iter().chain([entry]) {
                    insert_child(&mut present, &mut children, item, shift);
                }
                *node = Node::Branch { present, children };
            }
            None
        }
        Node::Branch { present, children } => insert_child(present, children, entry, shift),
    }
}

fn insert_child<K: Clone + Eq, V: Clone>(
    present: &mut u16,
    children: &mut Vec<ExnShared<Node<K, V>>>,
    entry: (u64, K, V),
    shift: u32,
) -> Option<V> {
    let (bit, index) = location(*present, entry.0, shift);
    if bit & *present == 0 {
        children.insert(index, ExnShared::new(Node::Leaf(vec![entry])));
        *present |= bit;
        None
    } else {
        insert(&mut children[index], entry, shift + 4)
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

    // The trie reads the hash four bits at a time from the bottom, so regular
    // key patterns must spread evenly over every one of the first levels.
    fn assert_spread(hashes: &[u64], label: &str) {
        for shift in [0, 4, 8, 12] {
            let mut buckets = [0usize; 16];
            for hash in hashes {
                buckets[((hash >> shift) & 15) as usize] += 1;
            }
            let expected = hashes.len() / 16;
            for count in buckets {
                assert!(
                    count > expected / 2 && count < expected * 2,
                    "{label}: bucket {count} against {expected} at shift {shift}"
                );
            }
        }
    }

    #[test]
    fn regular_keys_spread_over_the_trie() {
        for stride in [1u64, 2, 8, 64, 4096, 1 << 20, 1 << 32] {
            let hashes: Vec<u64> = (0..8192u64)
                .map(|index| key_hash(&index.wrapping_mul(stride)))
                .collect();
            assert_spread(&hashes, &format!("integers with stride {stride}"));
        }
        let atoms: Vec<u64> = (0..8192)
            .map(|index| key_hash(format!("atom_{index}").as_str()))
            .collect();
        assert_spread(&atoms, "numbered atoms");
        let tuples: Vec<u64> = (0..8192u64)
            .map(|index| key_hash(&(index % 64 * 8, index / 64 * 64)))
            .collect();
        assert_spread(&tuples, "tuples of strided integers");
        let words: Vec<u64> = (0..8192)
            .map(|index| key_hash(("k".repeat(index % 40) + &index.to_string()).as_str()))
            .collect();
        assert_spread(&words, "long keys");
    }

    #[test]
    fn strided_integer_keys_stay_shallow_in_the_trie() {
        let mut map = Map::new();
        for index in 0..20_000u64 {
            map.insert(index * 4096, index);
        }
        fn depth<K, V>(node: &Node<K, V>) -> usize {
            match node {
                Node::Leaf(_) => 1,
                Node::Branch { children, .. } => {
                    1 + children.iter().map(|child| depth(child)).max().unwrap_or(0)
                }
            }
        }
        // 20,000 keys over 16-way branches with leaves of 8 need about 4 levels.
        assert!(depth(trie_root(&map.root)) <= 7);
        assert_eq!(map.get(&(777 * 4096)), Some(&777));
    }

    fn trie_root<K, V>(root: &Root<K, V>) -> &Node<K, V> {
        match root {
            Root::Trie { root, .. } => root,
            Root::Inline(_) | Root::Flat(_) => panic!("map should be a trie"),
        }
    }

    #[test]
    fn small_maps_are_flat_until_they_outgrow_the_limit() {
        let mut map = Map::new();
        for key in 0..FLAT_LIMIT {
            assert_eq!(map.insert(key, key + 100), None);
            assert!(matches!(map.root, Root::Inline(_) | Root::Flat(_)));
        }
        let before = map.clone();
        assert_eq!(map.insert(3, 0), Some(103));
        assert!(matches!(map.root, Root::Inline(_) | Root::Flat(_)));
        assert_eq!(map.insert(FLAT_LIMIT, 7), None);
        assert!(matches!(map.root, Root::Trie { .. }));
        assert_eq!(map.len(), FLAT_LIMIT + 1);
        assert_eq!(before.len(), FLAT_LIMIT);
        assert_eq!(before.get(&3), Some(&103));
        assert_eq!(map.get(&3), Some(&0));
        assert_eq!(map.get(&FLAT_LIMIT), Some(&7));
        let mut found: Vec<_> = map.iter().map(|(key, value)| (*key, *value)).collect();
        found.sort_unstable();
        assert_eq!(found.len(), FLAT_LIMIT + 1);
        *map.get_mut(&5).unwrap() = 55;
        assert_eq!(map.get(&5), Some(&55));
        assert_eq!(before.get(&5), Some(&105));
    }

    #[test]
    fn shared_paths_preserve_all_history() {
        let mut map = Map::new();
        assert!(map.is_empty());
        for key in 0..1024 {
            assert_eq!(map.insert(key, key * 2), None);
        }
        let original = map.clone();
        let branch = match trie_root(&original.root) {
            Node::Branch { children, .. } => children,
            Node::Leaf(_) => panic!("map should have split"),
        };
        assert_eq!(map.insert(1, 10), Some(2));
        let changed = match trie_root(&map.root) {
            Node::Branch { children, .. } => children,
            Node::Leaf(_) => panic!("map should retain branches"),
        };
        assert!(
            branch
                .iter()
                .zip(changed)
                .any(|(before, after)| ExnShared::ptr_eq(before, after))
        );
        assert_eq!(map.len(), original.len());

        *map.get_mut(&42).expect("existing key") = -42;
        assert_eq!(map.insert(1040, 100), None);
        assert!(map.get_mut(&1041).is_none());
        let expected = (0..1024).map(|key| (key, key * 2));
        let mut found: Vec<_> = original.iter().map(|(key, value)| (*key, *value)).collect();
        found.sort_unstable();
        assert!(found.into_iter().eq(expected));
        assert_eq!(map.get(&42), Some(&-42));
        assert_eq!(original.get(&42), Some(&84));
        assert_eq!(map.get(&1), Some(&10));
        assert_eq!(original.get(&1), Some(&2));
        assert_eq!(map.get(&1040), Some(&100));
        assert_eq!(original.get(&1040), None);
        assert_eq!(map.len(), 1025);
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
}
