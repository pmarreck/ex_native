//! A list of keyword lists has no named fields until Enum.concat/1
//! consumes the outer list. Keep that boundary across helper calls.
use super::{Source, Sources, TypeKey};
impl Source {
    pub(in super::super) fn batch(layout: TypeKey, items: Sources) -> Sources {
        items
            .into_iter()
            .filter(|s| !s.contains_layout(layout) && !matches!(s, Source::Unknown))
            .map(|s| Source::Batch(layout, Box::new(s)))
            .collect()
    }
    pub(in super::super) fn flatten(items: Sources) -> Sources {
        items
            .into_iter()
            .map(|s| match s {
                Source::Batch(_, item) => *item,
                Source::Parameter(index, keys) if keys.is_empty() => Source::Flattened(index),
                _ => Source::Unknown,
            })
            .collect()
    }
}
