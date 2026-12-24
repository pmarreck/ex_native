// Map order `canonical`: a map iterates its entries in the exact order of its keys, so
// equal maps look the same however they were made.
//
// A small map stores a new key at its place. A map with an index, or in parts, stores new
// keys at the end, and finds the order when something iterates it. It remembers the order
// until it gets another key. Then only the new keys are sorted, and merged with the order
// from before.
//
// Cost for n entries, of which k are new since the last iteration: O(k log n) comparisons,
// and O(n) to copy the places. Keys that were added in ascending order need no places.
use std::cmp::Ordering;

// The order of map keys in Erlang, where an integer is before an equal float. The
// compiler makes the implementation for unions and for encoded keys.
pub trait TermOrder {
    fn term_cmp(&self, other: &Self) -> Ordering;
}

impl TermOrder for () {
    fn term_cmp(&self, _other: &Self) -> Ordering {
        Ordering::Equal
    }
}

impl TermOrder for i64 {
    #[inline(always)]
    fn term_cmp(&self, other: &Self) -> Ordering {
        self.cmp(other)
    }
}

// An atom
impl TermOrder for &'static str {
    #[inline]
    fn term_cmp(&self, other: &Self) -> Ordering {
        self.cmp(other)
    }
}

impl<T: TermOrder> TermOrder for ExnShared<T> {
    fn term_cmp(&self, other: &Self) -> Ordering {
        (**self).term_cmp(other)
    }
}

macro_rules! tuple_order {
    ($($name:ident $field:tt),+) => {
        impl<$($name: TermOrder),+> TermOrder for ($($name,)+) {
            fn term_cmp(&self, other: &Self) -> Ordering {
                Ordering::Equal$(.then_with(|| self.$field.term_cmp(&other.$field)))+
            }
        }
    };
}
tuple_order!(A 0);
tuple_order!(A 0, B 1);
tuple_order!(A 0, B 1, C 2);
tuple_order!(A 0, B 1, C 2, D 3);
tuple_order!(A 0, B 1, C 2, D 3, E 4);
tuple_order!(A 0, B 1, C 2, D 3, E 4, F 5);
tuple_order!(A 0, B 1, C 2, D 3, E 4, F 5, G 6);
tuple_order!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7);
tuple_order!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8);
tuple_order!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9);
tuple_order!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10);
tuple_order!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10, L 11);

// Where a small map, which has no gaps, stores a new key. Keys often arrive in ascending
// order, so this looks at the last one first.
#[inline]
fn place_for<K: TermOrder, V>(entries: &[Option<(K, V)>], key: &K) -> usize {
    let smaller = |entry: &Option<(K, V)>| match entry {
        Some((other, _)) => other.term_cmp(key).is_lt(),
        None => true,
    };
    match entries.split_last() {
        Some((last, before)) if !smaller(last) => before.partition_point(smaller),
        _ => entries.len(),
    }
}

// Puts the entries of a small map, which has no gaps, in order.
fn arrange<K: TermOrder, V>(entries: &mut [Option<(K, V)>]) {
    for sorted in 1..entries.len() {
        let mut at = sorted;
        while at > 0
            && let (Some((before, _)), Some((key, _))) = (&entries[at - 1], &entries[at])
            && before.term_cmp(key).is_gt()
        {
            entries.swap(at - 1, at);
            at -= 1;
        }
    }
}

enum KeyPlaces {
    // The entries are stored in key order.
    Stored,
    // Positions of the entries in key order. Some may be gaps by now.
    At(Vec<u32>),
}

// The order of the first `covered` positions.
struct KeyOrder {
    places: KeyPlaces,
    covered: usize,
}

#[derive(Clone)]
struct KnownOrder {
    // The order before the newest keys were added.
    before: Option<ExnShared<KeyOrder>>,
    now: ExnOnceCell<ExnShared<KeyOrder>>,
}

impl KnownOrder {
    const fn unknown() -> Self {
        Self {
            before: None,
            now: ExnOnceCell::new(),
        }
    }

    // After a key was stored at a new position.
    #[inline]
    fn grew(&mut self) {
        if let Some(now) = self.now.take() {
            self.before = Some(now);
        }
    }

    fn known(&self) -> Option<&KeyPlaces> {
        self.now.get().map(|order| &order.places)
    }

    fn places<'a, K: TermOrder + 'a>(
        &self,
        used: usize,
        live: usize,
        key: &dyn Fn(u32) -> Option<&'a K>,
    ) -> &KeyPlaces {
        let now = || ExnShared::new(KeyOrder::next(self.before.as_deref(), used, live, key));
        &self.now.get_or_init(now).places
    }
}

impl KeyOrder {
    // All keys are different, so no two are equal in order.
    #[inline(never)]
    fn next<'a, K: TermOrder + 'a>(
        before: Option<&Self>,
        used: usize,
        live: usize,
        key: &dyn Fn(u32) -> Option<&'a K>,
    ) -> Self {
        let less = |left: &u32, right: &u32| match (key(*left), key(*right)) {
            (Some(left), Some(right)) => left.term_cmp(right).is_lt(),
            _ => false,
        };
        let filled = |at: &u32| key(*at).is_some();
        let covered = before.map_or(0, |order| order.covered);
        let new: Vec<u32> = (covered as u32..used as u32).filter(filled).collect();
        let mut old: Vec<u32> = match before.map(|order| &order.places) {
            Some(KeyPlaces::At(places)) => places.clone(),
            _ => {
                let last = (0..covered as u32).rev().find(filled);
                if last
                    .iter()
                    .chain(&new)
                    .is_sorted_by(|left, right| less(left, right))
                {
                    let places = KeyPlaces::Stored;
                    return Self {
                        places,
                        covered: used,
                    };
                }
                (0..covered as u32).collect()
            }
        };
        if live < used {
            old.retain(filled);
        }
        // To find the key of a position takes longer than to compare two keys.
        let mut new: Vec<(u32, &K)> = new
            .into_iter()
            .filter_map(|at| key(at).map(|found| (at, found)))
            .collect();
        new.sort_unstable_by(|(_, left), (_, right)| left.term_cmp(right));
        let mut places = Vec::with_capacity(old.len() + new.len());
        let mut rest = &old[..];
        for (at, found) in new {
            let smaller = |other: &u32| key(*other).is_some_and(|key| key.term_cmp(found).is_lt());
            let (smaller, larger) = rest.split_at(rest.partition_point(smaller));
            places.extend_from_slice(smaller);
            places.push(at);
            rest = larger;
        }
        places.extend_from_slice(rest);
        Self {
            places: KeyPlaces::At(places),
            covered: used,
        }
    }
}
