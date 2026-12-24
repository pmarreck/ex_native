//! The iteration order a program's maps guarantee. Each order has its own
//! runtime representation, with the same interface, in `runtime/`.
//!
//! * `Insertion`: iteration follows insertion order at every size (a dense
//!   entry array plus a keyed hash index for large maps).
//! * `Canonical`: iteration follows the exact term order of the keys at every
//!   size, so equal maps iterate the same. The storage is that of `Insertion`,
//!   and a large map finds the order when something iterates it. The default.
//! * `Hash`: iteration follows ascending keyed-hash order at every size, so
//!   it differs from run to run; the smallest representation.
//!
//! The emitter takes the order as an argument so that one place selects it. The
//! command line flag, environment variable and configuration layers choose it.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MapOrder {
    Insertion,
    #[default]
    Canonical,
    Hash,
}

impl MapOrder {
    #[cfg(test)]
    pub const ALL: [MapOrder; 3] = [MapOrder::Insertion, MapOrder::Canonical, MapOrder::Hash];

    /// The runtime template that implements the order.
    pub fn template(self) -> &'static str {
        match self {
            MapOrder::Insertion => concat!(
                include_str!("runtime/map_by_insertion.rs"),
                "\n",
                include_str!("runtime/map_parts.rs"),
                "\n",
                include_str!("runtime/map.rs")
            ),
            MapOrder::Canonical => concat!(
                include_str!("runtime/map_by_key.rs"),
                "\n",
                include_str!("runtime/map_parts.rs"),
                "\n",
                include_str!("runtime/map.rs")
            ),
            MapOrder::Hash => include_str!("runtime/map_hashed.rs"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_order_has_a_distinct_template() {
        let templates: std::collections::BTreeSet<_> =
            MapOrder::ALL.iter().map(|order| order.template()).collect();
        assert_eq!(templates.len(), MapOrder::ALL.len());
        assert_eq!(MapOrder::default(), MapOrder::Canonical);
    }
}
