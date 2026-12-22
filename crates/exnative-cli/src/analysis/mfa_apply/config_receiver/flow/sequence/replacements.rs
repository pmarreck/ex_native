use super::{BTreeMap, BTreeSet, Side, Site, Source, Usage, Writes};
use crate::analysis::mfa_apply::config_receiver::sources::Selection;
impl Usage {
    // Replace a field only when no read can precede the first write,
    // and a concrete value is known at every reaching write site.
    // An escaped writer or an incomplete summary keeps the
    // conservative union of startup and run-time values.
    pub(in super::super) fn replacements(
        &self,
        writes: &Writes,
        copied: &BTreeSet<usize>,
        paths: &super::super::Paths,
        restored: &mut BTreeSet<(usize, Vec<String>)>,
    ) -> BTreeSet<(usize, Vec<String>)> {
        use super::super::super::sources::Key;
        // Copying one field protects that field from pruning. It
        // cannot expose a different key in the same startup list.
        let protects = |cell: usize, key: &str| {
            copied.contains(&cell)
                && writes
                    .iter()
                    .any(|(target, value, site)| match value.copied_root() {
                        Some(Source::Cell(i, _, keys, _)) if cell == *i => {
                            // A whole-map copy already contributes a demand
                            // at its own read. It cannot observe an earlier
                            // field killed before that particular snapshot.
                            if *target != cell
                                && keys.is_empty()
                                && matches!(value, Source::Cell(_, None, _, Some(_)))
                                && self
                                    .lists
                                    .get(&(*target, site.store))
                                    .is_some_and(|list| list.map_source == Some(cell))
                            {
                                return false;
                            }
                            let fields = value.copied_fields();
                            // The read of this particular snapshot already
                            // participates in the backward demand analysis.
                            if *target == cell
                                && fields.is_some()
                                && self
                                    .lists
                                    .get(&(cell, site.store))
                                    .is_some_and(|list| list.forwards(key))
                            {
                                return false;
                            }
                            keys.first()
                                .or(fields.as_ref())
                                .is_none_or(|field| field.unresolved() || field.may_read(key))
                        }
                        Some(Source::Entry(i, ..)) => cell == *i,
                        _ => false,
                    })
        };
        let mut fields = BTreeMap::<_, BTreeSet<Site>>::new();
        let mut computed = BTreeSet::new();
        let mut copies = BTreeMap::<_, BTreeSet<_>>::new();
        let mut first = BTreeSet::new();
        let mut last = BTreeSet::new();
        for (cell, source, site) in writes {
            // A helper can specialize separately for a forwarded setting
            // and a literal update. A whole copy supplies its own fields
            // through Paths::copies even without a literal member here.
            if let Source::Cell(input, None, keys, Some(read)) = source
                && input != cell
                && keys.is_empty()
                && let Some(caller) = site.caller
                && self.allows(*cell, *site, Side::Both)
            {
                copies
                    .entry((*cell, site.store))
                    .or_default()
                    .insert((caller, Some(*read)));
            }
            if self
                .lists
                .get(&(*cell, site.store))
                .is_some_and(|list| list.single || list.complete())
                && let Source::Member(Selection { key: Key::Any, .. }, _, value, Side::Both) =
                    source
                && matches!(value.as_ref(), Source::Stored(..))
            {
                computed.insert((*cell, site.store));
            }
            if self.reaching.contains_key(cell)
                && let Source::Member(
                    Selection {
                        key: Key::Literal(key),
                        ..
                    },
                    _,
                    value,
                    side,
                ) = source
                && !protects(*cell, key)
                && matches!(value.as_ref(), Source::Stored(..))
                && self.allows(*cell, *site, Side::Both)
            {
                match side {
                    Side::Both => {
                        fields
                            .entry((*cell, vec![key.clone()]))
                            .or_default()
                            .insert(site.store);
                    }
                    Side::First => {
                        first.insert((*cell, key, *site));
                    }
                    Side::Last => {
                        last.insert((*cell, key, *site));
                    }
                    Side::Each => (),
                }
            }
        }
        // An argument in the middle need not be an endpoint. Require both
        // endpoints at the same invocation before dropping a startup value.
        for (cell, key, site) in first.intersection(&last) {
            fields
                .entry((*cell, vec![(*key).clone()]))
                .or_default()
                .insert(site.store);
        }
        // Replacing a whole keyword list can remove the selected field.
        // A surviving default of Keyword.get belongs to the caller, not
        // to the previous contents of the written application setting.
        // Only count a forwarded argument when every reaching call
        // passes a whole read directly. The write summaries omit unknown
        // sources, so their absence cannot prove a complete replacement.
        let forwarded: BTreeSet<_> = copies
            .into_iter()
            .filter_map(|((cell, store), seen)| {
                self.inputs
                    .get(&store)?
                    .iter()
                    .all(|input| {
                        self.calls
                            .get(&(cell, input.0))
                            .is_some_and(|d| d == &super::Demand::default())
                            || seen.contains(input)
                    })
                    .then_some((cell, store))
            })
            .collect();
        if !self.lists.is_empty() || !forwarded.is_empty() || !self.restored_maps.is_empty() {
            for (cell, keys) in paths.application_fields() {
                if self.restored_maps.contains(&cell) && keys.len() == 1 {
                    restored.insert((cell, keys));
                    continue;
                }
                if let [key] = keys.as_slice()
                    && !protects(cell, key)
                    && let Some(sites) = self.reaching.get(&cell)
                {
                    // A saved copy can predate an intervening assignment.
                    // If every reaching write forwards this field unchanged,
                    // only the original read contributes to the result.
                    if !sites.is_empty()
                        && self.startup.get(&cell).is_some_and(|seen| seen.reads(key))
                        && sites.iter().all(|site| {
                            self.lists
                                .get(&(cell, *site))
                                .is_some_and(|list| list.forwards(key))
                        })
                    {
                        restored.insert((cell, keys));
                        continue;
                    }
                    for site in sites {
                        // A complete list either supplies the selected
                        // field itself or removes it. The dynamic write pass
                        // still validates its value for every candidate key.
                        if forwarded.contains(&(cell, *site))
                            || computed.contains(&(cell, *site))
                            || self.lists.get(&(cell, *site)).is_some_and(|list| {
                                list.map_source.is_some_and(|source| source != cell)
                                    || list.computed_map
                                    || list.complete()
                                    || list.forwards(key)
                            })
                            || self
                                .lists
                                .get(&(cell, *site))
                                .and_then(|list| list.names.as_ref())
                                .is_some_and(|names| !names.contains(key))
                        {
                            fields
                                .entry((cell, keys.clone()))
                                .or_default()
                                .insert(*site);
                        }
                    }
                }
            }
        }
        fields
            .into_iter()
            .filter_map(|(field, sites)| {
                if field.1.first().is_some_and(|key| {
                    self.startup
                        .get(&field.0)
                        .is_some_and(|seen| seen.reads(key))
                }) {
                    return None;
                }
                self.reaching
                    .get(&field.0)?
                    .is_subset(&sites)
                    .then_some(field)
            })
            .collect()
    }
}
