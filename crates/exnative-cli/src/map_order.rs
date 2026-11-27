//! The iteration order a program's maps guarantee. Each order has its own
//! runtime representation, with the same interface, in `runtime/`.
//!
//! * `Insertion`: iteration follows insertion order at every size (a dense
//!   entry array plus a keyed hash index for large maps). The default.
//! * `Sorted`: iteration follows term order of the keys at every size.
//! * `Hash`: iteration follows ascending keyed-hash order at every size, so
//!   it differs from run to run; the smallest representation.
//!
//! The emitter takes the order as an argument so that one place selects it. The
//! command line flag, environment variable and configuration layers choose it.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MapOrder {
    #[default]
    Insertion,
    // Chosen by the map order flag, which is wired after integration; tests build them.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "selected by a flag that is not wired yet")
    )]
    Sorted,
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "selected by a flag that is not wired yet")
    )]
    Hash,
}

impl MapOrder {
    #[cfg(test)]
    pub const ALL: [MapOrder; 3] = [MapOrder::Insertion, MapOrder::Sorted, MapOrder::Hash];

    /// The runtime template that implements the order.
    pub fn template(self) -> &'static str {
        match self {
            MapOrder::Insertion => include_str!("runtime/map.rs"),
            MapOrder::Sorted => include_str!("runtime/map_sorted.rs"),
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
        assert_eq!(MapOrder::default(), MapOrder::Insertion);
    }
}
