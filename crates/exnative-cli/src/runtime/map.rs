use super::ExnShared;
use std::borrow::Borrow;
use std::hash::{BuildHasher, Hash, Hasher};

// A fixed hash, like the one BEAM uses for map keys: keys are program atoms
// and values, so there is no adversarial input to randomize against, and a
// short-key multiplicative mix is several times cheaper than SipHash.
#[derive(Clone, Copy, Default)]
struct KeyHash;

struct KeyHasher(u64);

impl BuildHasher for KeyHash {
    type Hasher = KeyHasher;

    fn build_hasher(&self) -> KeyHasher {
        KeyHasher(0x9E37_79B9_7F4A_7C15)
    }
}

impl KeyHasher {
    #[inline(always)]
    fn add(&mut self, word: u64) {
        self.0 = (self.0.rotate_left(5) ^ word).wrapping_mul(0x517C_C1B7_2722_0A95);
    }
}

impl Hasher for KeyHasher {
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        let (words, rest) = bytes.as_chunks::<8>();
        for word in words {
            self.add(u64::from_le_bytes(*word));
        }
        if !rest.is_empty() {
            let mut last = [0u8; 8];
            last[..rest.len()].copy_from_slice(rest);
            self.add(u64::from_le_bytes(last) ^ ((rest.len() as u64) << 56));
        }
    }

    #[inline]
    fn write_u8(&mut self, value: u8) {
        self.add(u64::from(value));
    }

    #[inline]
    fn write_u64(&mut self, value: u64) {
        self.add(value);
    }

    #[inline]
    fn write_usize(&mut self, value: usize) {
        self.add(value as u64);
    }

    #[inline]
    fn finish(&self) -> u64 {
        // The trie consumes the low bits first, so fold the high bits down.
        let mixed = self.0 ^ (self.0 >> 32);
        let mixed = mixed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        mixed ^ (mixed >> 29)
    }
}

const LEAF_SIZE: usize = 8;

#[derive(Clone)]
pub struct Map<K, V> {
    seed: KeyHash,
    len: usize,
    root: ExnShared<Node<K, V>>,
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

impl<K, V> Map<K, V> {
    pub fn new() -> Self {
        Self::with_capacity(0)
    }

    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            seed: KeyHash,
            len: 0,
            root: ExnShared::new(Node::Leaf(Vec::with_capacity(capacity.min(LEAF_SIZE)))),
        }
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn iter(&self) -> impl Iterator<Item = (&K, &V)> {
        let mut branch = Vec::<std::slice::Iter<'_, ExnShared<Node<K, V>>>>::new();
        let mut next = Some(&*self.root);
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

    pub fn get<Q: Eq + Hash + ?Sized>(&self, key: &Q) -> Option<&V>
    where
        K: Borrow<Q>,
    {
        let mut node = &*self.root;
        if let Node::Leaf(entries) = node
            && entries.len() <= 3
        {
            return entries
                .iter()
                .find_map(|(_, candidate, value)| (candidate.borrow() == key).then_some(value));
        }
        let hash = self.seed.hash_one(key);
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

impl<K: Clone + Eq + Hash, V: Clone> Map<K, V> {
    pub fn insert(&mut self, key: K, value: V) -> Option<V> {
        // A key already in a single-leaf map is replaced without hashing it.
        if let Node::Leaf(entries) = &*self.root
            && let Some(index) = entries.iter().position(|(_, stored, _)| *stored == key)
            && let Node::Leaf(entries) = ExnShared::make_mut(&mut self.root)
        {
            return Some(std::mem::replace(&mut entries[index].2, value));
        }
        let hash = self.seed.hash_one(&key);
        let previous = insert(&mut self.root, (hash, key, value), 0);
        self.len += usize::from(previous.is_none());
        previous
    }

    pub fn get_mut<Q: Eq + Hash + ?Sized>(&mut self, key: &Q) -> Option<&mut V>
    where
        K: Borrow<Q>,
    {
        if let Node::Leaf(entries) = &*self.root {
            let index = entries
                .iter()
                .position(|(_, stored, _)| <K as Borrow<Q>>::borrow(stored) == key)?;
            let Node::Leaf(entries) = ExnShared::make_mut(&mut self.root) else {
                unreachable!("the root stays a leaf");
            };
            return Some(&mut entries[index].2);
        }
        let hash = self.seed.hash_one(key);
        let mut node = &mut self.root;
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::hash::Hasher;

    #[test]
    fn shared_paths_preserve_all_history() {
        let mut map = Map::new();
        assert!(map.is_empty());
        for key in 0..1024 {
            assert_eq!(map.insert(key, key * 2), None);
        }
        let original = map.clone();
        let branch = match original.root.as_ref() {
            Node::Branch { children, .. } => children,
            Node::Leaf(_) => panic!("map should have split"),
        };
        assert_eq!(map.insert(1, 10), Some(2));
        let changed = match map.root.as_ref() {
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
