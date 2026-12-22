//! Track the first and last occurrences of repeated keyword entries.
use super::{BTreeSet, Side, Source, Sources};
use crate::analysis::mfa_apply::config_receiver::sources::{Key, Selection};
// Fold in both directions only for lists containing repeated literal
// atom keys. Retain the endpoints through parameter substitution.
pub(in super::super) fn duplicates(
    entries: &[(Sources, Sources)],
    layout: crate::shapes::TypeKey,
    roots: &mut Sources,
) {
    let mut seen = BTreeSet::new();
    let mut repeated = BTreeSet::new();
    for (keys, _) in entries {
        let Some(Source::Stored(_, origin)) = keys.first().filter(|_| keys.len() == 1) else {
            continue;
        };
        let Some(site) = origin else { continue };
        let name = &site.name;
        if !seen.insert(name) {
            repeated.insert(name);
        }
    }
    if repeated.is_empty() {
        return;
    }
    let duplicate = |value: &Source| matches!(value, Source::Member(Selection { key: Key::Literal(name), .. }, ..) if repeated.contains(name));
    let mut last = Sources::new();
    for (keys, fields) in entries {
        // The list can arrive through an argument or contain one. Carry
        // every row through the same substitution as the endpoints.
        roots.extend(
            super::super::insert(Sources::new(), keys, fields.clone(), layout)
                .into_iter()
                .filter(duplicate)
                .map(|v| v.on_side(Side::Each)),
        );
        last = super::super::insert(last, keys, fields.clone(), layout);
    }
    *roots = std::mem::take(roots)
        .into_iter()
        .map(|v| {
            if matches!(v, Source::Member(_, _, _, Side::Both)) && duplicate(&v) {
                v.on_side(Side::First)
            } else {
                v
            }
        })
        .collect();
    roots.extend(
        last.into_iter()
            .filter(duplicate)
            .map(|v| v.on_side(Side::Last)),
    );
}
