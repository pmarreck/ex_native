//! A computed field in a written map can supply a receiver even
//! when no default mentions its name. Build the set of candidates
//! only when a write needs it, and retain literal overwrite exclusions.
use super::super::super::{
    COMPUTED_FIELD,
    sources::{Key, Selection},
};
use super::super::{BTreeMap, FunctionId, Paths, Source, Summary};
use std::collections::BTreeSet;

/// The first pass bounds projections using literal layouts. Count only
/// finite chains of constructed members, never the depth of a read
/// (a recursive reader could otherwise keep increasing the bound).
pub(super) fn depth(source: &Source) -> usize {
    let mut current = source;
    let mut depth = 0;
    loop {
        match current {
            Source::Values(_, _, item) => current = item,
            Source::Member(_, _, item, _) | Source::TupleField(_, Some(_), item) => {
                depth += 1;
                current = item;
            }
            _ => return depth,
        }
    }
}

#[derive(Default)]
pub(super) struct Fields {
    named: BTreeSet<(usize, Vec<String>)>,
    projected: BTreeMap<usize, BTreeSet<Vec<Selection>>>,
}

pub(super) fn candidates(paths: &Paths, summaries: &BTreeMap<FunctionId, Summary<'_>>) -> Fields {
    let mut candidates = Fields {
        named: paths.application_fields(),
        ..Fields::default()
    };
    candidates.named.extend(paths.replaced.iter().cloned());
    for summary in summaries.values() {
        for (source, _) in summary.receivers.keys() {
            if let Source::Cell(cell, _, path, _) = source
                && !path.iter().any(Selection::unresolved)
            {
                if let Some(names) = path
                    .iter()
                    .map(Selection::literal)
                    .collect::<Option<Vec<_>>>()
                {
                    candidates.named.insert((*cell, names));
                } else {
                    candidates
                        .projected
                        .entry(*cell)
                        .or_default()
                        .insert(path.clone());
                }
            }
        }
    }
    candidates
}

pub(super) fn selected<'a>(
    keys: &[&Selection],
    cell: usize,
    candidates: impl FnOnce() -> &'a Fields,
) -> Vec<Vec<String>> {
    if let Some(names) = keys.iter().map(|key| key.literal()).collect::<Option<_>>() {
        return vec![names];
    }
    let candidates = candidates();
    let mut result: BTreeSet<_> = candidates
        .named
        .iter()
        .filter(|(target, names)| {
            *target == cell
                && names.len() == keys.len()
                && keys
                    .iter()
                    .zip(names)
                    .all(|(field, name)| field.may_read(name))
        })
        .map(|(_, names)| names.clone())
        .collect();

    // A computed write and read can agree on a key outside every
    // named field. Intersect their projections one component at a time
    // so that literal siblings and removed keys stay excluded.
    if let Some(reads) = candidates.projected.get(&cell) {
        for read in reads.iter().filter(|read| read.len() == keys.len()) {
            let common = keys.iter().zip(read).map(|(write, read)| {
                let key = match (&write.key, &read.key) {
                    (Key::Literal(k), _) | (_, Key::Literal(k)) => k.as_str(),
                    (Key::Any, Key::Any) => COMPUTED_FIELD,
                    _ => return None,
                };
                (write.may_read(key) && read.may_read(key)).then(|| key.to_owned())
            });
            result.extend(common.collect::<Option<Vec<_>>>());
        }
    }
    result.into_iter().collect()
}
