//! A complete local list retains its own sequence of tuple fields.
//! Substitution resolves those fields before a collector chooses a row.
use super::{Key, Source, Sources, TypeKey, field, projection::Ordinal, single_key, tuple_field};

type Entry = (Sources, Sources);

// A helper can choose the key to replace. Retain the comparison on
// each row until that helper's parameters are in the caller's scope.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(in super::super) struct LocalRow {
    layout: TypeKey,
    pub(super) fields: Sources,
    removed: std::collections::BTreeSet<Key>,
}

impl LocalRow {
    fn exclude(mut self, removed: &Key) -> Option<Self> {
        match single_key(&field(0, &self.fields)) {
            Some(k) if &k == removed => return None,
            Some(Key::Literal(_)) if matches!(removed, Key::Literal(_)) => (),
            _ => {
                self.removed.insert(removed.clone());
            }
        }
        Some(self)
    }

    pub(super) fn resolve(
        &self,
        args: &[Sources],
        paths: &super::Paths,
        resolve: &mut impl FnMut(super::Operation) -> Sources,
    ) -> Option<Self> {
        let fields = self
            .fields
            .iter()
            .flat_map(|v| v.resolve_with(args, paths, resolve))
            .collect();
        let mut row = Self {
            layout: self.layout,
            fields,
            removed: Default::default(),
        };
        for key in super::resolve_removed(&self.removed, args) {
            row = row.exclude(&key)?;
        }
        Some(row)
    }
}
impl Source {
    // A finite bound on length still admits exponentially many ordered
    // results in a recursive merge. Budget distinct sequences separately.
    // Keep earlier facts monotonically and widen a whole new batch at
    // once, so no traversal order determines which elements survive.
    pub(in super::super) fn extend_pairs(known: &mut Sources, incoming: Sources, limit: usize) {
        if !incoming.iter().any(|v| matches!(v, Self::LocalPairs(_))) {
            known.extend(incoming);
            return;
        }
        let count = known
            .union(&incoming)
            .filter(|value| matches!(value, Self::LocalPairs(_)))
            .take(limit.saturating_add(2))
            .count();
        if count <= limit.saturating_add(1) {
            known.extend(incoming);
            return;
        }
        for value in incoming {
            if !known.contains(&value) {
                if let Self::LocalPairs(rows) = value {
                    Self::unranked(known, &rows);
                } else {
                    known.insert(value);
                }
            }
        }
    }

    // A list whose order is no longer known can still supply a tuple
    // to a positional match or a named value to get_values or Map.new.
    fn unranked(roots: &mut Sources, rows: &[LocalRow]) {
        for row in rows {
            roots.extend(Self::values(row.fields.clone()));
            let keys = field(0, &row.fields);
            let values = field(1, &row.fields);
            roots.extend(super::insert(Sources::new(), &keys, values, row.layout));
        }
    }

    pub(in super::super) fn local_pair(
        layout: TypeKey,
        keys: &Sources,
        fields: &Sources,
    ) -> LocalRow {
        let mut pair = tuple_field(0, Some(layout), keys.clone());
        pair.extend(tuple_field(1, Some(layout), fields.clone()));
        LocalRow {
            layout,
            fields: pair,
            removed: Default::default(),
        }
    }

    pub(in super::super) fn prepend_pairs(
        roots: &mut Sources,
        prefix: Vec<LocalRow>,
        limit: usize,
    ) {
        let mut joined = Sources::new();
        let mut unknown = roots.is_empty();
        roots.retain(|root| match root {
            Self::LocalPairs(tail) => {
                if prefix.len().saturating_add(tail.len()) <= limit {
                    let rows = prefix
                        .iter()
                        .chain(tail.iter())
                        .cloned()
                        .collect::<Vec<_>>();
                    joined.insert(Self::LocalPairs(rows.into()));
                } else {
                    // A recursive builder can exceed the finite prefix
                    // bound. Keep its possible items without an ordinal.
                    unknown = true;
                    Self::unranked(&mut joined, tail);
                }
                false
            }
            Self::ListLength(0) => {
                joined.insert(Self::LocalPairs(prefix.clone().into()));
                false
            }
            Self::Member(..) => true,
            _ => {
                unknown = true;
                true
            }
        });
        if unknown {
            Self::unranked(&mut joined, &prefix);
        }
        roots.extend(joined);
    }

    // Keyword.put and Keyword.delete remove every occurrence of the
    // selected name. Other entries keep their relative order. If the
    // caller supplies a key later, defer that test until substitution.
    pub(in super::super) fn update_pairs(
        roots: &mut Sources,
        keys: &Sources,
        put: Option<(TypeKey, &Sources)>,
        limit: usize,
    ) {
        // Apply each possible literal edit to a separate sequence. The
        // key prepended by put is the same key removed from the tail.
        let mut changed = Sources::new();
        roots.retain(|root| {
            let rows: &[LocalRow] = match root {
                Self::LocalPairs(rows) => rows,
                Self::ListLength(0) => &[],
                _ => return true,
            };
            // A runtime atom may name any existing key, or none of
            // them. Model each distinct match once. In the no-match
            // case retain the original rows, including duplicates.
            // A put still contributes its new pair for later lookups.
            let mut choices = keys.clone();
            if choices.is_empty() {
                choices.insert(Self::Unknown);
            }
            if choices.iter().any(|source| source.key() == Key::Any) {
                for row in rows {
                    choices.extend(
                        field(0, &row.fields)
                            .into_iter()
                            .filter(|k| matches!(k.key(), Key::Literal(_))),
                    );
                }
            }
            for source in choices {
                let key = source.key();
                let mut next = Vec::new();
                if let Some((layout, value)) = put {
                    next.push(Self::local_pair(layout, &Sources::from([source]), value));
                }
                if key == Key::Any {
                    next.extend_from_slice(rows);
                } else {
                    next.extend(rows.iter().cloned().filter_map(|row| row.exclude(&key)));
                }
                if next.len() <= limit.saturating_add(1) {
                    changed.insert(Self::LocalPairs(next.into()));
                } else {
                    Self::unranked(&mut changed, &next);
                }
            }
            false
        });
        Self::extend_pairs(roots, changed, limit);
    }

    // insert() omits Literal and Unknown values. When projecting a key from a
    // local keyword list, preserve Unknown if any matching row (up through the
    // first definite match in scan direction) carried an omitted value.
    pub(super) fn local_pairs_omitted(
        rows: &[LocalRow],
        key: &Key,
        removed: &std::collections::BTreeSet<Key>,
        reverse: bool,
    ) -> bool {
        if *key != Key::Any && removed.contains(key) {
            return false;
        }
        let check = |row: &LocalRow| -> Option<bool> {
            if *key != Key::Any && row.removed.contains(key) {
                return None;
            }
            let row_keys = field(0, &row.fields);
            let definite = single_key(&row_keys);
            if let (Some(Key::Literal(a)), Key::Literal(b)) = (&definite, key)
                && a != b
            {
                return None;
            }
            let row_vals = field(1, &row.fields);
            if row_vals.is_empty() || row_vals.iter().any(super::updates::omitted_by_insert) {
                return Some(true);
            }
            if *key != Key::Any && definite.as_ref() == Some(key) && row.removed.is_empty() {
                return Some(false);
            }
            None
        };
        if reverse {
            rows.iter().rev().find_map(check).unwrap_or(false)
        } else {
            rows.iter().find_map(check).unwrap_or(false)
        }
    }

    pub(in super::super) fn local_pairs(roots: &Sources) -> Option<Vec<Vec<Entry>>> {
        let mut lists = Vec::new();
        for root in roots {
            match root {
                Self::Member(..) => continue,
                Self::ListLength(0) => lists.push(Vec::new()),
                Self::LocalPairs(rows) => {
                    let mut entries = Vec::with_capacity(rows.len());
                    for row in rows.iter() {
                        let keys = field(0, &row.fields);
                        let values = field(1, &row.fields);
                        if keys.is_empty() {
                            return None;
                        }
                        if values.is_empty() {
                            return None;
                        }
                        entries.push((keys, values));
                    }
                    lists.push(entries);
                }
                _ => return None,
            }
        }
        (!lists.is_empty()).then_some(lists)
    }

    pub(in super::super) fn local_values(roots: &Sources, keys: &Sources) -> Option<Sources> {
        let key = single_key(keys)?;
        let mut result = Sources::new();
        for list in Self::local_pairs(roots)? {
            let mut rows = Vec::new();
            for (keys, values) in list {
                if let Some(candidate) = single_key(&keys) {
                    if candidate == key {
                        rows.push((true, values));
                    } else if !matches!((&candidate, &key), (Key::Literal(_), Key::Literal(_))) {
                        return None;
                    }
                } else if keys.iter().any(|source| {
                    let candidate = source.key();
                    candidate == key
                        || !matches!((&candidate, &key), (Key::Literal(_), Key::Literal(_)))
                }) {
                    rows.push((false, values));
                }
            }
            // A conditional match changes the ranks on either side but
            // cannot displace a guaranteed match on the opposite end.
            // Count possible predecessors and successors independently
            // instead of enumerating every subset of optional matches.
            let len = rows.len();
            let mut required_after = rows.iter().filter(|(required, _)| *required).count();
            if required_after == 0 {
                result.insert(Self::ListLength(0));
            }
            let mut required_before = 0;
            for (index, (required, values)) in rows.into_iter().enumerate() {
                required_after -= usize::from(required);
                let before = required_before..=index;
                let after = required_after..=len - index - 1;
                required_before += usize::from(required);
                // Bound each value's expansion by the number of input
                // rows. Keep all candidates when exact ranks cost more.
                if before.clone().count().saturating_mul(after.clone().count()) > len {
                    result.extend(Self::values(values));
                    continue;
                }
                for left in before {
                    for right in after.clone() {
                        let position = Ordinal::new(left, left + 1 + right);
                        result.extend(Self::elements(Some(position), values.clone()));
                    }
                }
            }
        }
        Some(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(name: &str) -> LocalRow {
        Source::local_pair(
            crate::analysis::Type::ATOM.canonical_key(),
            &Sources::from([Source::Literal("callback".into())]),
            &Sources::from([Source::Literal(name.into())]),
        )
    }

    fn merge(names: &[&str], limit: usize) -> Sources {
        let mut roots = Sources::from([Source::ListLength(0)]);
        for _ in 0..8 {
            let mut incoming = Sources::new();
            for name in names {
                let mut branch = roots.clone();
                Source::prepend_pairs(&mut branch, vec![row(name)], limit);
                incoming.extend(branch);
            }
            let previous = roots.len();
            Source::extend_pairs(&mut roots, incoming, limit);
            let ordered = roots
                .iter()
                .filter(|v| matches!(v, Source::LocalPairs(_)))
                .count();
            assert!(ordered <= limit + 1);
            if roots.len() == previous {
                return roots;
            }
        }
        panic!("recursive list merge did not converge");
    }

    #[test]
    fn recursive_pair_builders_reach_a_fixed_point() {
        for (names, limit) in [
            (&["a", "b"][..], 8),
            (&["a", "b", "c", "d", "e", "f"][..], 8),
            (&["a", "b"][..], 2),
        ] {
            let roots = merge(names, limit);
            for name in names {
                assert!(Source::values(row(name).fields).is_subset(&roots));
            }
            if names.len() == 2 && limit == 8 {
                for (a, b) in [("a", "b"), ("b", "a")] {
                    assert!(roots.contains(&Source::LocalPairs(vec![row(a), row(b)].into())));
                }
            }
        }
    }

    #[test]
    fn long_keyword_update_keeps_the_displaced_receiver() {
        let mut first = row("original");
        let layout = first.layout;
        let receiver = Source::Parameter(0, Vec::new());
        first.fields.extend(tuple_field(
            1,
            Some(layout),
            Sources::from([receiver.clone()]),
        ));
        let mut roots = Sources::from([Source::LocalPairs(vec![first].into())]);
        for _ in 0..5 {
            Source::update_pairs(
                &mut roots,
                &Sources::from([Source::Unknown]),
                Some((layout, &Sources::from([Source::Literal("new".into())]))),
                1,
            );
        }
        let keys = Sources::from([Source::Literal("callback".into())]);
        assert!(super::super::lookup(&roots, &keys, &Default::default()).contains(&receiver));
    }

    #[test]
    fn key_lookup_ignores_local_pairs_and_sibling_members_without_dropping_unknown() {
        let layout = crate::analysis::Type::ATOM.canonical_key();
        let router = Source::Cell(0, None, Vec::new(), None);
        let sibling = Source::Cell(1, None, Vec::new(), None);
        let key_x = Sources::from([Source::Literal("x".into())]);
        let key_y = Sources::from([Source::Literal("y".into())]);
        let paths = Default::default();

        // A local keyword list carries both its positional LocalPairs view
        // and its named Member view. Projecting :x must keep only the cell.
        let mut kw = Sources::from([Source::LocalPairs(
            vec![
                Source::local_pair(layout, &key_y, &Sources::from([sibling.clone()])),
                Source::local_pair(layout, &key_x, &Sources::from([router.clone()])),
            ]
            .into(),
        )]);
        kw = super::super::insert(kw, &key_y, Sources::from([sibling.clone()]), layout);
        kw = super::super::insert(kw, &key_x, Sources::from([router.clone()]), layout);
        assert!(super::super::lookup(&kw, &key_x, &paths) == Sources::from([router.clone()]));

        // A sibling map field must not pollute the projected key with Unknown.
        let mut map =
            super::super::insert(Sources::new(), &key_y, Sources::from([sibling]), layout);
        map = super::super::insert(map, &key_x, Sources::from([router.clone()]), layout);
        assert!(super::super::lookup(&map, &key_x, &paths) == Sources::from([router.clone()]));

        // An actual unknown branch must still propagate through key lookup.
        let mut with_unknown = kw;
        with_unknown.insert(Source::Unknown);
        assert!(
            super::super::lookup(&with_unknown, &key_x, &paths)
                == Sources::from([router.clone(), Source::Unknown])
        );

        // LocalPairs values omitted by insert() (Unknown or Literal) must not
        // disappear on key lookup, while a definite earlier match still shadows
        // a later omitted duplicate.
        let unknown_pair = Sources::from([Source::LocalPairs(
            vec![Source::local_pair(
                layout,
                &key_x,
                &Sources::from([Source::Unknown]),
            )]
            .into(),
        )]);
        assert!(
            super::super::lookup(&unknown_pair, &key_x, &paths) == Sources::from([Source::Unknown])
        );

        let mixed_vals = Sources::from([router.clone(), Source::Unknown]);
        let mut mixed_kw = Sources::from([Source::LocalPairs(
            vec![Source::local_pair(layout, &key_x, &mixed_vals)].into(),
        )]);
        mixed_kw = super::super::insert(mixed_kw, &key_x, mixed_vals, layout);
        assert!(
            super::super::lookup(&mixed_kw, &key_x, &paths)
                == Sources::from([router.clone(), Source::Unknown])
        );

        let literal_val = Sources::from([Source::LocalPairs(
            vec![Source::local_pair(
                layout,
                &key_x,
                &Sources::from([Source::Literal("handler".into())]),
            )]
            .into(),
        )]);
        assert!(
            super::super::lookup(&literal_val, &key_x, &paths) == Sources::from([Source::Unknown])
        );

        let mut shadowed_unknown = Sources::from([Source::LocalPairs(
            vec![
                Source::local_pair(layout, &key_x, &Sources::from([router.clone()])),
                Source::local_pair(layout, &key_x, &Sources::from([Source::Unknown])),
            ]
            .into(),
        )]);
        shadowed_unknown = super::super::insert(
            shadowed_unknown,
            &key_x,
            Sources::from([router.clone()]),
            layout,
        );
        assert!(
            super::super::lookup(&shadowed_unknown, &key_x, &paths)
                == Sources::from([router.clone()])
        );
        // Under last-match (Map.new / collected), the trailing Unknown wins.
        let Some(Source::LocalPairs(rows)) = shadowed_unknown
            .iter()
            .find(|s| matches!(s, Source::LocalPairs(_)))
        else {
            unreachable!()
        };
        assert!(Source::local_pairs_omitted(
            rows,
            &Key::Literal("x".into()),
            &Default::default(),
            true,
        ));

        // Key::Any in removed must not match Key::Any as definite exclusion.
        let without_any = Source::Without(
            Box::new(router.clone()),
            std::collections::BTreeSet::from([Key::Any]),
            false,
        );
        assert!(
            super::super::lookup(
                &Sources::from([without_any]),
                &Sources::from([Source::Unknown]),
                &paths,
            ) == Sources::from([Source::Cell(
                0,
                None,
                vec![super::super::Selection {
                    key: Key::Any,
                    removed: std::collections::BTreeSet::from([Key::Any]),
                }],
                None,
            )])
        );
    }
}
