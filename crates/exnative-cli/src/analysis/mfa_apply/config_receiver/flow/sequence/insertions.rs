//! Track newly inserted callback fields separately from startup values.
use super::{BTreeSet, Program, Site, Source, Usage, Writes};
impl Usage {
    // No startup choice exists for a newly inserted key. A computed
    // update may preserve or insert it. Rebuild the field from reaching
    // writes only if each store puts an atom into this same setting and
    // each reaching site supplied its own concrete value to the trace.
    pub(super) fn capture_insertions(
        &mut self,
        program: &Program,
        cell: usize,
        sites: &BTreeSet<Site>,
        writes: &Writes,
        selected: &BTreeSet<String>,
    ) {
        use super::super::super::sources::{Key, Side};
        let entry = &program.application_env[cell];
        let Some(inserted) = entry
            .keyword_assignments
            .as_ref()
            .and_then(|m| m.map_insertions.as_ref())
        else {
            return;
        };
        let Some(crate::shapes::Shape::Map(_, Some(initial))) = entry
            .initial
            .as_ref()
            .and_then(|v| program.shapes.get(v.ty))
        else {
            return;
        };
        // An unrestricted key has no literal name at the store. The
        // receiver can still name the exact field read from a snapshot.
        let computed = inserted.contains_key(&None);
        let candidates = inserted
            .keys()
            .flatten()
            .chain(selected.iter().filter(|_| computed))
            // A numeric field has no startup module to preserve either.
            .filter(|name| {
                initial
                    .get(*name)
                    .is_none_or(|ty| ty.is_integer() || ty.is_float())
            })
            .collect::<Vec<_>>();
        if candidates.is_empty() {
            return;
        }
        let mut seen = BTreeSet::new();
        for (id, source, site) in writes {
            if cell != *id || !sites.contains(&site.store) {
                continue;
            }
            if let Source::Member(key, _, value, Side::Both) = source {
                if site.caller.is_some()
                    || matches!(key.key, Key::Parameter(_))
                    || !matches!(value.as_ref(), Source::Stored(_, Some(_)))
                {
                    return;
                }
                seen.insert(site.store);
            }
        }
        if sites.is_subset(&seen) {
            self.inserted.extend(
                candidates
                    .into_iter()
                    .map(|name| (cell, vec![name.clone()])),
            );
        }
    }
}
