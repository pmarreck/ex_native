//! Preserve keyword entries that can share a key at run time.
use super::{BTreeSet, Side, Source, Sources};
use crate::analysis::mfa_apply::config_receiver::sources::{Key, Selection};
// A computed key can duplicate any named key. First lookup, map
// collection and enumeration must each see their own matching rows.
pub(in super::super) fn duplicates(
    entries: &[(Sources, Sources)],
    layout: crate::shapes::TypeKey,
    roots: &mut Sources,
) {
    let mut seen = BTreeSet::new();
    let mut repeated = BTreeSet::new();
    let mut computed = false;
    for (keys, _) in entries {
        let Some(Source::Stored(_, Some(site))) = keys.first().filter(|_| keys.len() == 1) else {
            computed |= !keys.is_empty();
            continue;
        };
        let name = &site.name;
        if !seen.insert(name) {
            repeated.insert(name);
        }
    }
    if repeated.is_empty() && !computed {
        return;
    }
    let duplicate = |value: &Source| match value {
        Source::Member(Selection { key, .. }, ..) => match key {
            Key::Literal(name) => repeated.contains(name),
            Key::Any | Key::Parameter(_) => true,
        },
        _ => false,
    };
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
