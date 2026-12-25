// A map is a dense array of entries, plus, once the map is large enough, a hash
// index from keys to positions in that array (the shape of an indexmap).
// Replacing the value of an existing key keeps its position. map_by_key.rs or
// map_by_insertion.rs has the order in which a map iterates its entries.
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
// Copying: updating a uniquely owned map does not copy. A small shared map that is
// updated is copied whole (Rc::make_mut). So is a large one the first time, which the
// inserts that made it have paid for. After that it continues in parts, which the old and
// the new value share (map_parts.rs). Then `entries` is empty and has no index, so only a
// search that finds nothing, and the end of an iteration, look at `parts`.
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

pub struct Map<K, V> {
    // A removed entry of an indexed map is None until the next compaction.
    entries: Vec<Option<(K, V)>>,
    live: usize,
    index: Option<Box<Flat<K, V>>>,
    parts: Option<Box<Parts<K, V>>>,
}

// What a flat map with an index has besides its entries.
struct Flat<K, V> {
    index: Index,
    // The same map in parts, once a copy has needed it. Other copies use it too, and
    // the map itself does if it changes later, so it is made at most once.
    parts: ExnOnceCell<Parts<K, V>>,
    order: KnownOrder,
}

impl<K, V> Flat<K, V> {
    fn new(index: Index, order: KnownOrder) -> Option<Box<Self>> {
        let parts = ExnOnceCell::new();
        Some(Box::new(Self {
            index,
            parts,
            order,
        }))
    }
}

// Open addressing with linear probing. A slot holds one more than the position
// of an entry, so zero marks an empty slot. `hashes` is parallel to the entries
// so that growing the table never rehashes keys.
// None of it depends on the type of the entries, so all maps use the same code.
struct Index {
    slots: Vec<u32>,
    hashes: Vec<u64>,
    // Set by a whole copy, in both maps. Unset again when the index is made for more
    // entries, or for the ones that are left, as those changes pay for another copy.
    copied: ExnOnceCell<()>,
}

impl Index {
    fn with_entries(hashes: Vec<u64>) -> Self {
        let mut index = Self {
            slots: vec![0; (hashes.len() * 2).next_power_of_two().max(32)],
            hashes: Vec::new(),
            copied: ExnOnceCell::new(),
        };
        index.hashes = hashes;
        index.rebuild();
        index
    }

    fn copy(&self) -> Self {
        Self {
            slots: self.slots.clone(),
            hashes: self.hashes.clone(),
            copied: ExnOnceCell::from(()),
        }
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
            self.copied = ExnOnceCell::new();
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
            parts: None,
        }
    }

    // The map of a literal. Its keys are different, and in the order in which a small map
    // stores them, and there are at most SCAN_LIMIT of them.
    #[inline]
    pub fn from_literal(entries: Vec<Option<(K, V)>>) -> Self {
        debug_assert!(entries.len() <= SCAN_LIMIT);
        Self {
            live: entries.len(),
            entries,
            index: None,
            parts: None,
        }
    }

    #[allow(dead_code, reason = "kept by calls of a library method with its name")]
    pub fn len(&self) -> usize {
        self.live
    }

    #[allow(dead_code, reason = "kept by calls of a library method with its name")]
    pub fn is_empty(&self) -> bool {
        self.live == 0
    }

    // The entries as they are stored, for results that do not depend on their order.
    pub fn unordered(&self) -> impl Iterator<Item = (&K, &V)> {
        MapIter {
            items: self.entries.iter(),
            rest: match &self.parts {
                Some(parts) => Rest::Parts(parts),
                None => Rest::None,
            },
        }
    }

    #[allow(dead_code, reason = "kept by calls of a library method with its name")]
    pub fn iter(&self) -> impl Iterator<Item = (&K, &V)>
    where
        K: TermOrder,
    {
        let rest = if self.index.is_some() || self.parts.is_some() {
            self.rest_in_order()
        } else {
            Rest::None
        };
        let items = match rest {
            Rest::FlatAt(..) => [].iter(),
            _ => self.entries.iter(),
        };
        MapIter { items, rest }
    }

    #[inline(never)]
    fn rest_in_order(&self) -> Rest<'_, K, V>
    where
        K: TermOrder,
    {
        if let Some(flat) = &self.index {
            let key = |at: u32| self.entries[at as usize].as_ref().map(|(key, _)| key);
            match flat.order.places(self.entries.len(), self.live, &key) {
                KeyPlaces::Stored => Rest::None,
                KeyPlaces::At(places) => Rest::FlatAt(&self.entries, places.iter()),
            }
        } else if let Some(parts) = &self.parts {
            let key = |at: u32| parts.entry(at as usize).map(|(key, _)| key);
            match parts.order.places(parts.used, self.live, &key) {
                KeyPlaces::Stored => Rest::Parts(parts),
                KeyPlaces::At(places) => Rest::PartsAt(parts, places.iter()),
            }
        } else {
            Rest::None
        }
    }

    // A map without an index is searched where get, get_mut and insert are inlined. The
    // other forms have functions of their own, which keeps that code short.
    fn scan<Q: Eq + ?Sized>(&self, key: &Q) -> Option<usize>
    where
        K: Borrow<Q>,
    {
        self.entries
            .iter()
            .position(|entry| matches!(entry, Some((candidate, _)) if candidate.borrow() == key))
    }

    #[allow(dead_code, reason = "kept by calls of a library method with its name")]
    pub fn get<Q: Eq + Hash + ?Sized>(&self, key: &Q) -> Option<&V>
    where
        K: Borrow<Q>,
    {
        if self.index.is_some() {
            return self.get_indexed(key);
        }
        for (candidate, value) in self.entries.iter().flatten() {
            if candidate.borrow() == key {
                return Some(value);
            }
        }
        self.parts.as_ref()?.part(key)
    }

    #[inline(never)]
    fn get_indexed<Q: Eq + Hash + ?Sized>(&self, key: &Q) -> Option<&V>
    where
        K: Borrow<Q>,
    {
        let index = &self.index.as_ref()?.index;
        let position = index.find(&self.entries, key_hash(key), key)?;
        self.entries[position].as_ref().map(|(_, value)| value)
    }
}

// The entries of an array, and then the rest. A map has only one of them.
struct MapIter<'a, K, V> {
    items: std::slice::Iter<'a, Option<(K, V)>>,
    rest: Rest<'a, K, V>,
}

enum Rest<'a, K, V> {
    None,
    Parts(&'a Parts<K, V>),
    Walk(Box<PartsWalk<'a, K, V>>),
    // At positions in key order
    FlatAt(&'a [Option<(K, V)>], std::slice::Iter<'a, u32>),
    PartsAt(&'a Parts<K, V>, std::slice::Iter<'a, u32>),
}

impl<'a, K, V> Iterator for MapIter<'a, K, V> {
    type Item = (&'a K, &'a V);

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        if let Some((key, value)) = self.items.find_map(Option::as_ref) {
            return Some((key, value));
        }
        if matches!(self.rest, Rest::None) {
            return None;
        }
        self.rest.next()
    }
}

impl<'a, K, V> Rest<'a, K, V> {
    #[inline(never)]
    fn next(&mut self) -> Option<(&'a K, &'a V)> {
        if let Self::Parts(parts) = self {
            *self = Self::Walk(Box::new(parts.walk()));
        }
        let (key, value) = match self {
            Self::Walk(walk) => walk.next()?,
            Self::FlatAt(entries, places) => {
                places.find_map(|&at| entries[at as usize].as_ref())?
            }
            Self::PartsAt(parts, places) => places.find_map(|&at| parts.entry(at as usize))?,
            Self::None | Self::Parts(_) => return None,
        };
        Some((key, value))
    }
}

impl<K: Clone, V: Clone> Clone for Map<K, V> {
    // O(n) for a small map and O(1) for one in parts. The first copy of a large flat map
    // is whole, and the second makes its parts, both in O(n).
    #[inline]
    fn clone(&self) -> Self {
        let (index, parts) = if self.index.is_some() || self.parts.is_some() {
            self.clone_index_or_parts()
        } else {
            (None, None)
        };
        Self {
            // The only place that copies entries, so that it can be inlined.
            entries: if parts.is_some() {
                Vec::new()
            } else {
                self.entries.clone()
            },
            live: self.live,
            index,
            parts,
        }
    }
}

type IndexOrParts<K, V> = (Option<Box<Flat<K, V>>>, Option<Box<Parts<K, V>>>);

impl<K: Clone, V: Clone> Map<K, V> {
    #[inline(never)]
    fn clone_index_or_parts(&self) -> IndexOrParts<K, V> {
        let Some(flat) = &self.index else {
            return (None, self.parts.clone());
        };
        if self.live <= LONGEST_COPIED || flat.index.copied.set(()).is_ok() {
            return (Flat::new(flat.index.copy(), flat.order.clone()), None);
        }
        let parts = flat.parts.get_or_init(|| {
            let mut parts = Parts::new();
            let mut push = |at: usize| {
                if let Some(entry) = &self.entries[at] {
                    parts.push(flat.index.hashes[at] as u32, entry.clone());
                }
            };
            // An order that is known already becomes the one in which they are stored.
            match flat.order.known() {
                Some(KeyPlaces::At(places)) => places.iter().for_each(|&at| push(at as usize)),
                _ => (0..self.entries.len()).for_each(&mut push),
            }
            parts
        });
        (None, Some(Box::new(parts.clone())))
    }
}

impl<K: Clone + Eq + Hash + TermOrder, V: Clone> Map<K, V> {
    // Before a change: whether the flat map also has parts. If so, it goes on in those.
    #[inline(always)]
    fn goes_on_in_parts(&mut self) -> bool {
        match &self.index {
            Some(flat) if flat.parts.get().is_some() => self.go_on_in_parts(),
            _ => false,
        }
    }

    #[inline(never)]
    fn go_on_in_parts(&mut self) -> bool {
        if let Some(mut flat) = self.index.take() {
            self.parts = flat.parts.take().map(Box::new);
        }
        self.entries = Vec::new();
        true
    }

    pub fn insert(&mut self, key: K, value: V) -> Option<V> {
        if self.index.is_some() {
            return self.insert_indexed(key, value);
        }
        let mut entries = self.entries.iter_mut().flatten();
        if let Some((_, stored)) = entries.find(|(candidate, _)| *candidate == key) {
            return Some(std::mem::replace(stored, value));
        }
        if let Some(parts) = &mut self.parts {
            let replaced = parts.insert(key, value);
            self.live += usize::from(replaced.is_none());
            return replaced;
        }
        // Without an index the array holds no tombstones.
        let place = place_for(&self.entries, &key);
        self.entries.insert(place, Some((key, value)));
        self.live += 1;
        if self.entries.len() > SCAN_LIMIT {
            self.index = Flat::new(Index::with_entries(self.hashes()), KnownOrder::unknown());
        }
        None
    }

    #[inline(never)]
    fn insert_indexed(&mut self, key: K, value: V) -> Option<V> {
        if self.goes_on_in_parts() {
            return self.insert(key, value);
        }
        let flat = self.index.as_mut()?;
        let index = &mut flat.index;
        let hash = key_hash(&key);
        if let Some(position) = index.find(&self.entries, hash, &key) {
            let (_, stored) = self.entries[position].as_mut()?;
            return Some(std::mem::replace(stored, value));
        }
        self.entries.push(Some((key, value)));
        self.live += 1;
        index.push(hash);
        flat.order.grew();
        None
    }

    pub fn value_mut<Q: Eq + Hash + ?Sized>(&mut self, key: &Q) -> Option<&mut V>
    where
        K: Borrow<Q>,
    {
        if self.index.is_some() {
            return self.value_mut_indexed(key);
        }
        let mut entries = self.entries.iter_mut().flatten();
        if let Some((_, value)) = entries.find(|(candidate, _)| candidate.borrow() == key) {
            return Some(value);
        }
        self.parts.as_mut()?.part_mut(key)
    }

    #[inline(never)]
    fn value_mut_indexed<Q: Eq + Hash + ?Sized>(&mut self, key: &Q) -> Option<&mut V>
    where
        K: Borrow<Q>,
    {
        if self.goes_on_in_parts() {
            return self.value_mut(key);
        }
        let index = &self.index.as_ref()?.index;
        let position = index.find(&self.entries, key_hash(key), key)?;
        self.entries[position].as_mut().map(|(_, value)| value)
    }

    pub fn remove_key<Q: Eq + Hash + ?Sized>(&mut self, key: &Q) -> Option<V>
    where
        K: Borrow<Q>,
    {
        if self.goes_on_in_parts() || self.parts.is_some() {
            return self.remove_from_parts(key);
        }
        let position = match &self.index {
            Some(flat) => flat.index.find(&self.entries, key_hash(key), key)?,
            None => self.scan(key)?,
        };
        let (_, value) = self.entries[position].take()?;
        self.live -= 1;
        if self.index.is_none() {
            self.entries.remove(position);
        } else if self.entries.len() - self.live > self.live {
            self.compact();
        }
        Some(value)
    }

    #[inline(never)]
    fn remove_from_parts<Q: Eq + Hash + ?Sized>(&mut self, key: &Q) -> Option<V>
    where
        K: Borrow<Q>,
    {
        let parts = self.parts.as_mut()?;
        let value = parts.remove_part(key)?;
        self.live -= 1;
        // Most positions are gaps: the live entries start again without them.
        if parts.used - self.live > self.live {
            *self = self.rebuilt();
        }
        Some(value)
    }

    // Drops the tombstones and rebuilds the index for the live entries, or
    // drops it when they fit below the scan limit.
    fn compact(&mut self) {
        self.entries.retain(Option::is_some);
        self.index = None;
        if self.entries.len() > SCAN_LIMIT {
            self.index = Flat::new(Index::with_entries(self.hashes()), KnownOrder::unknown());
        } else {
            arrange(&mut self.entries);
        }
    }

    // The same map without gaps: in parts if it is still large, and flat if not.
    fn rebuilt(&self) -> Self {
        let mut map = Self::new();
        let mut parts = Parts::new();
        for (key, value) in self.unordered() {
            if self.live > LONGEST_COPIED {
                parts.push(key_hash(key) as u32, (key.clone(), value.clone()));
            } else {
                map.insert(key.clone(), value.clone());
            }
        }
        if self.live > LONGEST_COPIED {
            map.live = self.live;
            map.parts = Some(Box::new(parts));
        }
        map
    }

    fn hashes(&self) -> Vec<u64> {
        self.entries
            .iter()
            .map(|entry| entry.as_ref().map_or(0, |(key, _)| key_hash(key)))
            .collect()
    }
}

impl<K: Clone + Eq + Hash + TermOrder, V: Clone, const N: usize> From<[(K, V); N]> for Map<K, V> {
    fn from(entries: [(K, V); N]) -> Self {
        let mut map = Self::with_capacity(N);
        for (key, value) in entries {
            map.insert(key, value);
        }
        map
    }
}

impl<K: Clone + Eq + Hash + TermOrder, V: Clone> FromIterator<(K, V)> for Map<K, V> {
    fn from_iter<I: IntoIterator<Item = (K, V)>>(entries: I) -> Self {
        let entries = entries.into_iter();
        let mut map = Self::with_capacity(entries.size_hint().0);
        for (key, value) in entries {
            map.insert(key, value);
        }
        map
    }
}
