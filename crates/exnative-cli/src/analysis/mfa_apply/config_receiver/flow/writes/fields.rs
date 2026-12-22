//! A computed field in a written map can supply a receiver even
//! when no default mentions its name. Build the set of candidates
//! only when a write needs it, and retain literal overwrite exclusions.
use super::super::super::sources::Selection;
use super::super::{BTreeMap, FunctionId, Paths, Source, Summary};
use std::collections::BTreeSet;

type Fields = BTreeSet<(usize, Vec<String>)>;

pub(super) fn candidates(paths: &Paths, summaries: &BTreeMap<FunctionId, Summary<'_>>) -> Fields {
    let mut candidates = paths.application_fields();
    candidates.extend(paths.replaced.iter().cloned());
    for summary in summaries.values() {
        for (source, _) in summary.receivers.keys() {
            if let Source::Cell(cell, _, path, _) = source
                && let Some(names) = path.iter().map(|k| k.literal()).collect::<Option<Vec<_>>>()
            {
                candidates.insert((*cell, names));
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
    candidates()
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
        .collect()
}
