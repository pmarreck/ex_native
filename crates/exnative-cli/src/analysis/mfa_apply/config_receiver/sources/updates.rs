//! Keep the removed fields and the inserted value together through calls.
use super::{BTreeSet, Key, Side, Source, Sources, Test, TypeKey, single_key};
// Map.pop! returns the original value and a map without that key.
// Looking up the removed key can only select a default. Keep the
// exclusion symbolic when a helper receives the key as an argument.
pub(in super::super) fn without(roots: Sources, keys: &Sources) -> Sources {
    let Some(key) = single_key(keys) else {
        return roots;
    };
    exclude(roots, BTreeSet::from([key]), false)
}

pub(super) fn exclude(roots: Sources, removed: BTreeSet<Key>, prepended: bool) -> Sources {
    if removed.is_empty() {
        return roots;
    }
    roots
        .into_iter()
        .map(|root| {
            root.transform(|root| match root {
                Source::Member(mut field, layout, value, side) => {
                    // A computed key may match any field except one that a
                    // later insertion definitely replaced. Retain those
                    // exclusions through list construction and calls.
                    let key = field.key.clone();
                    if !matches!(key, Key::Literal(_)) {
                        field.removed.extend(removed.iter().cloned());
                    }
                    let tests = removed.iter().map(|k| Test(key.clone(), k.clone(), false));
                    Source::Member(field, layout, value, side).guarded(tests)
                }
                Source::Cell(..)
                | Source::Parameter(..)
                | Source::Collected(..)
                | Source::FieldParameter(..)
                | Source::Entry(..) => Source::Without(Box::new(root), removed.clone(), prepended),
                Source::Without(inner, mut old, before) => {
                    old.extend(removed.iter().cloned());
                    Source::Without(inner, old, before || prepended)
                }
                other => other,
            })
        })
        .collect()
}

// Track origin across a local map write. Only a matching lookup
// exposes the inserted value. A call can supply either key later.
pub(in super::super) fn insert(
    roots: Sources,
    keys: &Sources,
    values: Sources,
    layout: TypeKey,
) -> Sources {
    let mut result = exclude(roots, single_key(keys).into_iter().collect(), true);
    let names: BTreeSet<_> = keys.iter().map(Source::key).collect();
    for name in names {
        for value in &values {
            // A recursive function can rebuild the same container. Each
            // distinct enclosing layout occurs only once on a finite path.
            if !matches!(value, Source::Literal(_) | Source::Unknown)
                && !value.contains_layout(layout)
            {
                result.insert(Source::Member(
                    super::Selection {
                        key: name.clone(),
                        removed: BTreeSet::new(),
                    },
                    layout,
                    Box::new(value.clone()),
                    Side::Both,
                ));
            }
        }
    }
    result
}
