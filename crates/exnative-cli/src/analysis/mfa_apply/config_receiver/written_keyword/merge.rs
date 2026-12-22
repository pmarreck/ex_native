//! Merge field facts across alternative map and keyword assignments.
use crate::wire::{KeywordAssignment, KeywordNames};
// A key is guaranteed only if every assignment supplies it. Join
// alternatives per key so different combinations do not require
// remembering every possible list.
pub(in super::super) fn merge(
    current: &mut KeywordAssignment,
    mut incoming: KeywordAssignment,
) -> bool {
    let old_count = current.non_atoms.len();
    current.non_atoms.extend(incoming.non_atoms);
    let mut changed = current.non_atoms.len() != old_count;
    changed |= incoming.any_non_atom && !current.any_non_atom;
    current.any_non_atom |= incoming.any_non_atom;
    current.guaranteed.retain(|key, names| {
        let Some(extra) = incoming.guaranteed.remove(key) else {
            changed = true;
            return false;
        };
        changed |= names.include(extra);
        true
    });
    changed |= current.updates_same_map && !incoming.updates_same_map;
    current.updates_same_map &= incoming.updates_same_map;
    changed |= merge_names(&mut current.possible, incoming.possible);
    changed | merge_names(&mut current.map_insertions, incoming.map_insertions)
}

fn merge_names<K: Ord>(
    current: &mut Option<std::collections::BTreeMap<K, KeywordNames>>,
    incoming: Option<std::collections::BTreeMap<K, KeywordNames>>,
) -> bool {
    let mut changed = false;
    if let Some(known) = current {
        if let Some(fields) = incoming {
            for (key, value) in fields {
                if let Some(existing) = known.get_mut(&key) {
                    changed |= existing.include(value);
                } else {
                    known.insert(key, value);
                    changed = true;
                }
            }
        } else {
            *current = None;
            changed = true;
        }
    }
    changed
}

impl KeywordNames {
    pub(in super::super) fn include(&mut self, extra: Self) -> bool {
        let before = self.atoms.len();
        self.atoms.extend(extra.atoms);
        let changed = before != self.atoms.len() || extra.unknown && !self.unknown;
        self.unknown |= extra.unknown;
        changed
    }
}
