//! The runtime's map in key order, and the order of encoded keys, which this module
//! includes for its tests.
#[expect(
    dead_code,
    reason = "map_runtime.rs tests the parts that do not depend on the order"
)]
mod typed_map {
    include!("runtime/map_by_key.rs");
    include!("runtime/map_parts.rs");
    include!("runtime/map.rs");

    mod order;
}

mod encoded;
