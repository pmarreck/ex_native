use super::{BTreeMap, BTreeSet, List, Side, Site, Source, Usage, Writes};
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
    ) -> BTreeSet<(usize, Vec<String>)> {
        use super::super::super::sources::Key;
        let mut fields = BTreeMap::<_, BTreeSet<Site>>::new();
        let mut computed = BTreeSet::new();
        let mut first = BTreeSet::new();
        let mut last = BTreeSet::new();
        for (cell, source, site) in writes {
            if self
                .lists
                .get(&(*cell, site.store))
                .is_some_and(|list| list.single || list.complete())
                && let Source::Member(Key::Any, _, value, Side::Both) = source
                && matches!(value.as_ref(), Source::Stored(..))
            {
                computed.insert((*cell, site.store));
            }
            if self.reaching.contains_key(cell)
                && !copied.contains(cell)
                && let Source::Member(Key::Literal(key), _, value, side) = source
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
        if !self.lists.is_empty() {
            for (cell, keys) in paths.application_fields() {
                if let [key] = keys.as_slice()
                    && !copied.contains(&cell)
                    && let Some(sites) = self.reaching.get(&cell)
                {
                    for site in sites {
                        // A complete list either supplies the selected
                        // field itself or removes it. The dynamic write pass
                        // still validates its value for every candidate key.
                        if computed.contains(&(cell, *site))
                            || self.lists.get(&(cell, *site)).is_some_and(List::complete)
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
