// A large map that grows or changes while something still uses the value before. The
// state of a GenServer is the usual case, as the server keeps the old state while a
// callback runs.
//
// Entries are in a tree by position, so iteration keeps the order of insertion. A second
// tree finds the position for the hash of a key. Values share the nodes of both. A change
// copies the nodes on one path that something else uses, and none if it has them alone.
//
// Cost for n entries: get, insert and remove O(log n), clone O(1), iteration O(n). As in
// a flat map, removals leave gaps, and the map is built again when most of it is gaps.
//
// A flat map is faster to build and to iterate, so maps have parts only after a change
// to a large one that has another owner.
use crate::ExnOnceCell;
use crate::ExnShared;

// Copying a shorter map costs about as much as copying the nodes of a path.
const LONGEST_COPIED: usize = 32;

const WIDTH: usize = 8;
const BITS: u32 = WIDTH.trailing_zeros();
const HASH_BITS: u32 = u32::BITS;

// Entries by position. All nodes have one type, as the compiler makes the code that
// copies and frees a node for each type of node and of map.
#[derive(Clone)]
enum Entries<K, V> {
    Empty,
    One((K, V)),
    Branch(ExnShared<[Entries<K, V>; WIDTH]>),
}

// Finds positions by hash, from its low bits up. Keys with the same hash share a list.
#[derive(Clone)]
enum Positions {
    Empty,
    One { hash: u32, position: u32 },
    Branch(ExnShared<[Positions; WIDTH]>),
    Same(ExnShared<Vec<u32>>),
}

#[derive(Clone)]
struct Parts<K, V> {
    positions: Positions,
    entries: Entries<K, V>,
    // The levels of branches above the entries.
    levels: u32,
    used: usize,
    order: KnownOrder,
}

impl Positions {
    fn with_hash(&self, hash: u32) -> &[u32] {
        let (mut node, mut shift) = (self, 0);
        loop {
            match node {
                Self::One {
                    hash: other,
                    position,
                } if *other == hash => return std::slice::from_ref(position),
                Self::Empty | Self::One { .. } => return &[],
                Self::Same(positions) => return positions,
                Self::Branch(nodes) => {
                    node = &nodes[digit(hash, shift)];
                    shift += BITS;
                }
            }
        }
    }

    fn insert(&mut self, hash: u32, position: u32, shift: u32) {
        match self {
            Self::Empty => *self = Self::One { hash, position },
            Self::Branch(nodes) => {
                ExnShared::make_mut(nodes)[digit(hash, shift)].insert(hash, position, shift + BITS)
            }
            Self::Same(positions) => ExnShared::make_mut(positions).push(position),
            Self::One {
                position: first, ..
            } if shift >= HASH_BITS => {
                *self = Self::Same(ExnShared::new(vec![*first, position]));
            }
            Self::One { hash: other, .. } => {
                let place = digit(*other, shift);
                let mut nodes = [const { Self::Empty }; WIDTH];
                nodes[place] = std::mem::replace(self, Self::Empty);
                nodes[digit(hash, shift)].insert(hash, position, shift + BITS);
                *self = Self::Branch(ExnShared::new(nodes));
            }
        }
    }

    // A branch that has one position left becomes that position, so the tree does not
    // keep nodes for keys that are gone.
    fn remove_position(&mut self, hash: u32, position: u32, shift: u32) {
        match self {
            Self::Empty | Self::One { .. } => *self = Self::Empty,
            Self::Same(positions) => {
                let positions = ExnShared::make_mut(positions);
                positions.retain(|&other| other != position);
                if let [position] = positions[..] {
                    *self = Self::One { hash, position };
                }
            }
            Self::Branch(nodes) => {
                let nodes = ExnShared::make_mut(nodes);
                nodes[digit(hash, shift)].remove_position(hash, position, shift + BITS);
                let mut used = nodes.iter().filter(|node| !matches!(node, Self::Empty));
                if let (Some(&Self::One { hash, position }), None) = (used.next(), used.next()) {
                    *self = Self::One { hash, position };
                }
            }
        }
    }
}

fn digit(hash: u32, shift: u32) -> usize {
    (hash >> shift) as usize % WIDTH
}

impl<K: Clone, V: Clone> Entries<K, V> {
    // The place of a position, with nodes that nothing else uses on the way to it.
    fn place(&mut self, position: usize, levels: u32) -> &mut Self {
        let mut node = self;
        for level in (0..levels).rev() {
            if matches!(node, Self::Empty) {
                *node = Self::Branch(ExnShared::new([const { Self::Empty }; WIDTH]));
            }
            let Self::Branch(nodes) = node else {
                unreachable!("entries are below all branches")
            };
            node = &mut ExnShared::make_mut(nodes)[(position >> (level * BITS)) % WIDTH];
        }
        node
    }

    fn value(&mut self, position: usize, levels: u32) -> Option<&mut V> {
        match self.place(position, levels) {
            Self::One((_, value)) => Some(value),
            _ => None,
        }
    }
}

impl<K, V> Parts<K, V> {
    fn entry(&self, position: usize) -> Option<&(K, V)> {
        let (mut node, mut shift) = (&self.entries, self.levels * BITS);
        loop {
            match node {
                Entries::Empty => return None,
                Entries::One(entry) => return Some(entry),
                Entries::Branch(nodes) => {
                    shift -= BITS;
                    node = &nodes[(position >> shift) % WIDTH];
                }
            }
        }
    }

    fn find<Q: Eq + ?Sized>(&self, hash: u32, key: &Q) -> Option<usize>
    where
        K: Borrow<Q>,
    {
        for &position in self.positions.with_hash(hash) {
            if let Some((candidate, _)) = self.entry(position as usize)
                && candidate.borrow() == key
            {
                return Some(position as usize);
            }
        }
        None
    }

    #[inline(never)]
    fn part<Q: Eq + Hash + ?Sized>(&self, key: &Q) -> Option<&V>
    where
        K: Borrow<Q>,
    {
        let position = self.find(key_hash(key) as u32, key)?;
        self.entry(position).map(|(_, value)| value)
    }

    fn walk(&self) -> PartsWalk<'_, K, V> {
        PartsWalk {
            nodes: std::slice::from_ref(&self.entries).iter(),
            above: Vec::new(),
        }
    }
}

impl<K: Clone, V: Clone> Parts<K, V> {
    fn new() -> Self {
        Self {
            positions: Positions::Empty,
            entries: Entries::Empty,
            levels: 0,
            used: 0,
            order: KnownOrder::unknown(),
        }
    }

    fn push(&mut self, hash: u32, entry: (K, V)) {
        let position = u32::try_from(self.used).unwrap_or_else(|_| std::process::abort());
        if self.used == 1 << (self.levels * BITS) {
            let first = std::mem::replace(&mut self.entries, Entries::Empty);
            self.levels += 1;
            *self.entries.place(0, 1) = first;
        }
        *self.entries.place(self.used, self.levels) = Entries::One(entry);
        self.positions.insert(hash, position, 0);
        self.used += 1;
        self.order.grew();
    }

    #[inline(never)]
    fn part_mut<Q: Eq + Hash + ?Sized>(&mut self, key: &Q) -> Option<&mut V>
    where
        K: Borrow<Q>,
    {
        let position = self.find(key_hash(key) as u32, key)?;
        self.entries.value(position, self.levels)
    }

    #[inline(never)]
    fn insert(&mut self, key: K, value: V) -> Option<V>
    where
        K: Eq + Hash,
    {
        let hash = key_hash(&key) as u32;
        if let Some(position) = self.find(hash, &key) {
            let stored = self.entries.value(position, self.levels)?;
            return Some(std::mem::replace(stored, value));
        }
        self.push(hash, (key, value));
        None
    }

    #[inline(never)]
    fn remove_part<Q: Eq + Hash + ?Sized>(&mut self, key: &Q) -> Option<V>
    where
        K: Borrow<Q>,
    {
        let hash = key_hash(key) as u32;
        let position = self.find(hash, key)?;
        let place = self.entries.place(position, self.levels);
        let removed = std::mem::replace(place, Entries::Empty);
        self.positions.remove_position(hash, position as u32, 0);
        match removed {
            Entries::One((_, value)) => Some(value),
            _ => None,
        }
    }
}

// The entries from left to right: the nodes left of one branch, and of those above it.
struct PartsWalk<'a, K, V> {
    nodes: std::slice::Iter<'a, Entries<K, V>>,
    above: Vec<std::slice::Iter<'a, Entries<K, V>>>,
}

impl<'a, K, V> Iterator for PartsWalk<'a, K, V> {
    type Item = &'a (K, V);

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            match self.nodes.next() {
                Some(Entries::One(entry)) => return Some(entry),
                Some(Entries::Branch(nodes)) => {
                    self.above
                        .push(std::mem::replace(&mut self.nodes, nodes.iter()));
                }
                Some(Entries::Empty) => {}
                None => self.nodes = self.above.pop()?,
            }
        }
    }
}
