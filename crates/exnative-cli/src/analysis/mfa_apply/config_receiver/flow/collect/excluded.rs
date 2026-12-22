//! A failed inequality test skips the write, leaving the last
//! surviving occurrence (or the seed) in place.
use super::super::super::sources::compare_keys;
use super::{Entries, Source, Sources, TypeKey, insert};

pub(super) fn collect(
    entries: Vec<Entries<'_>>,
    exclusions: &Sources,
    dest: Option<&str>,
    seed: &Sources,
    layout: TypeKey,
) -> Sources {
    let target = dest.map(|name| Sources::from([Source::Literal(name.into())]));
    let mut results = Sources::new();
    for branch in entries {
        // Make one choice per comprehension, not one per row.
        for excluded in exclusions {
            let mut current = seed.clone();
            for (keys, values) in branch.iter() {
                let mut next = Sources::new();
                for key in keys {
                    let field = Sources::from([key.clone()]);
                    let output = target.as_ref().unwrap_or(&field);
                    let written = insert(current.clone(), output, values.clone(), layout);
                    next.extend(compare_keys(key, excluded, &current, &written));
                }
                current = next;
            }
            results.extend(current);
        }
    }
    results
}
