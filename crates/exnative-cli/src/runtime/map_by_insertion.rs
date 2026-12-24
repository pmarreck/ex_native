// Map order `insertion`: a map iterates its entries in the order in which they are stored,
// which is the order in which their keys were added. This is the part of the map that
// map_by_key.rs replaces for key order.

pub trait TermOrder {}
impl<K> TermOrder for K {}

// Where a small map stores a new key.
#[inline(always)]
fn place_for<K, V>(entries: &[Option<(K, V)>], _key: &K) -> usize {
    entries.len()
}

fn arrange<K, V>(_entries: &mut [Option<(K, V)>]) {}

#[derive(Clone)]
struct KnownOrder;

impl KnownOrder {
    const fn unknown() -> Self {
        Self
    }

    #[inline(always)]
    fn grew(&mut self) {}

    fn known(&self) -> Option<&KeyPlaces> {
        None
    }

    fn places<'a, K: 'a>(
        &self,
        _used: usize,
        _live: usize,
        _key: &dyn Fn(u32) -> Option<&'a K>,
    ) -> &KeyPlaces {
        &KeyPlaces::Stored
    }
}

#[allow(dead_code, reason = "this order never has other places")]
enum KeyPlaces {
    Stored,
    At(Vec<u32>),
}
