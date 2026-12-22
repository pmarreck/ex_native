//! Resolve written lists before validating receiver paths. A definite
//! position in a stored list is relative to just that assignment.
use super::super::super::paths::{PairKey, RowSource, RowSources};
use super::super::{FunctionId, Summary, sequence::Usage};
use super::{BTreeMap, BTreeSet, Paths, Program, Side, Source, Writes, fields};

pub(super) fn include(
    paths: &mut Paths,
    program: &Program,
    usage: &Usage,
    mut startup: BTreeMap<usize, Vec<String>>,
    writes: &Writes,
    summaries: &BTreeMap<FunctionId, Summary<'_>>,
    copied: &BTreeSet<usize>,
) {
    let shapes = &program.shapes;
    let cells = &program.application_env;
    let row_fields = std::cell::OnceCell::new();
    for (cell, setting) in cells.iter().enumerate() {
        let Some((sites, keep_startup)) = usage.list_sites(cell) else {
            continue;
        };
        if copied.contains(&cell) {
            continue;
        }
        // A missing startup setting can expose the getter's own
        // default even if the first application write is skipped.
        let absent = setting.initial.is_none() && !paths.boot_set.contains(&cell);
        if sites.is_empty() && !absent {
            // No assignment can reach a receiver. A snapshot taken
            // before the write still has the original keyword order.
            // Drop the layout witnesses before restoring the order.
            // Otherwise even a write after the last read can supply a row.
            paths.replace_rows(cell, true);
            if let Some(order) = startup.remove(&cell) {
                paths.restore_order(cell, order);
            }
            continue;
        }
        let mut assigned = BTreeSet::new();
        let mut rows = BTreeSet::new();
        let mut forwarded = BTreeSet::new();
        let mut sources = RowSources::default();
        for (read, source) in usage.row_reads(cell) {
            sources.reads.entry(read).or_default().insert(source);
        }
        let mut restored = BTreeMap::<RowSource, BTreeSet<RowSource>>::new();
        let stores = writes
            .iter()
            .filter(|(target, _, site)| {
                cell == *target
                    && sites.contains(&site.store)
                    && usage.allows(cell, *site, Side::Both)
            })
            .map(|(_, source, site)| (source, usage.row_store(cell, *site), Some(site.store)));
        // A deletion removes all stored rows, but a subsequent getter
        // may supply its own list. Do not expose it to other getters.
        let fallbacks = summaries
            .values()
            .flat_map(|s| &s.fallbacks)
            .filter(|(target, _, site)| {
                let read = site.store.addr();
                *target == cell
                    && (usage.deletion_reaches(cell, read)
                        || (absent && usage.sees_startup(cell, read)))
            })
            .map(|(_, source, site)| (source, RowSource::Fallback(site.store.addr()), None));
        for (source, assignment, store) in stores.chain(fallbacks) {
            if let Source::Cell(from, None, keys, Some(getter)) = source
                && *from == cell
                && keys.is_empty()
                && let Some(original) = sources.reads.get(&getter.addr())
            {
                let values = restored.entry(assignment).or_default();
                values.extend(original);
                // This identity only selects a fallback when the
                // absent branch produced rows for that getter.
                values.insert(RowSource::Fallback(getter.addr()));
                assigned.extend(store);
            }
            if let Source::Values(side, row, item) = source {
                if matches!(item.as_ref(), Source::Cell(..)) {
                    assigned.extend(store);
                    forwarded.insert((*side, *row, assignment, *item.clone()));
                    continue;
                }
                let mut keys = Vec::new();
                let mut value = item.as_ref();
                let pair = matches!(value, Source::Member(_, layout, ..) if shapes.is_list_domain(layout.ty()));
                while let Source::Member(field, _, inner, _) = value {
                    keys.push(field);
                    value = inner;
                }
                if let Source::Stored(ty, origin) = value {
                    if keys.iter().any(|field| field.unresolved()) {
                        continue;
                    }
                    // Position selects the entire pair even when its key
                    // has no finite set of names. Project the map fields
                    // directly instead of guessing a key from the defaults.
                    let (pair, fields) = match keys.split_first() {
                        Some((key, rest)) if pair => match key.literal() {
                            Some(name) => (Some(PairKey::Named(name)), keys.as_slice()),
                            None => (Some(PairKey::Computed), rest),
                        },
                        _ => (None, keys.as_slice()),
                    };
                    assigned.extend(store);
                    for names in fields::selected(fields, cell, || {
                        row_fields.get_or_init(|| fields::candidates(paths, summaries))
                    }) {
                        rows.insert((
                            *side,
                            *row,
                            pair.clone(),
                            names,
                            *ty,
                            origin.as_deref().cloned(),
                            assignment,
                        ));
                    }
                }
            }
        }
        if sites
            .difference(&assigned)
            .all(|&site| usage.empty_write(cell, site))
        {
            if rows.iter().any(|(_, _, pair, ..)| pair.is_some()) {
                paths.save_pairs(
                    cell,
                    startup.get(&cell).map(Vec::as_slice),
                    usage.saved_reads(cell),
                );
            }
            paths.replace_rows(cell, keep_startup);
            // Resolve chains of saved lists, without allocating another
            // copy of each row or revisiting cycles of the same stores.
            if !restored.is_empty() {
                for visible in sources.reads.values_mut() {
                    let mut pending: Vec<_> = visible.iter().copied().collect();
                    while let Some(source) = pending.pop() {
                        for &next in restored.get(&source).into_iter().flatten() {
                            if visible.insert(next) {
                                pending.push(next);
                            }
                        }
                    }
                }
            }
            for (side, row, pair, keys, ty, origin, assignment) in rows {
                let id = paths.list_len(cell).unwrap_or_default();
                sources.rows.insert(id, assignment);
                paths.list_row(cell, (side, row, pair), keys, ty.ty(), origin, shapes);
            }
            for (side, row, assignment, input) in forwarded {
                let id = paths.list_len(cell).unwrap_or_default();
                sources.rows.insert(id, assignment);
                sources.forwarded.insert(id, input);
                paths.forwarded_row(cell, side, row);
            }
            paths.row_sources.insert(cell, sources);
        }
    }
}
