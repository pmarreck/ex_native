//! The runtime's map, which this module includes for its tests. Random changes to maps
//! that others still use have to agree with a plain list of entries, for each version
//! that is still there.
include!("runtime/map_by_insertion.rs");
include!("runtime/map_parts.rs");
include!("runtime/map.rs");

mod flat;
mod shared;
