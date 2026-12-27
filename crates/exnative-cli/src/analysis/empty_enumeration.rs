//! The place in Elixir's Enum that raises Enum.EmptyError.

/// Each clause that raises the error. The native helpers name it, since the
/// stack shows the called overload, and for some functions the source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EmptyEnumeration {
    Max,
    MaxSorter,
    Min,
    MinSorter,
    MaxBy,
    MaxBySorter,
    MinBy,
    MinBySorter,
    MinMax,
    MinMaxSorter,
    MinMaxBy,
    MinMaxBySorter,
    RandomList,
    RandomRange,
    Random,
    ReduceList,
    Reduce,
}

impl EmptyEnumeration {
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "max" => Self::Max,
            "max_sorter" => Self::MaxSorter,
            "min" => Self::Min,
            "min_sorter" => Self::MinSorter,
            "max_by" => Self::MaxBy,
            "max_by_sorter" => Self::MaxBySorter,
            "min_by" => Self::MinBy,
            "min_by_sorter" => Self::MinBySorter,
            "min_max" => Self::MinMax,
            "min_max_sorter" => Self::MinMaxSorter,
            "min_max_by" => Self::MinMaxBy,
            "min_max_by_sorter" => Self::MinMaxBySorter,
            "random_list" => Self::RandomList,
            "random_range" => Self::RandomRange,
            "random" => Self::Random,
            "reduce_list" => Self::ReduceList,
            "reduce" => Self::Reduce,
            _ => return None,
        })
    }
}
