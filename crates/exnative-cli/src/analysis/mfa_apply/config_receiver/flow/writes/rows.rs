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
        // A computed list can be one arm of the same assignment as a
        // literal. Keep its element type even when the literal alone
        // accounts for every index. The startup atoms can still be
        // excluded when every path to the getter replaces the list.
        if writes.iter().any(|(target, source, site)| {
            *target == cell
                && matches!(source, Source::Unknown)
                && sites.contains(&site.store)
                && usage.allows(cell, *site, Side::Both)
        }) {
            if !keep_startup {
                paths.exclude_initial_atoms(cell);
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
            if let Source::Values(row, item) = source {
                if matches!(item.as_ref(), Source::Cell(..)) {
                    assigned.extend(store);
                    forwarded.insert((*row, assignment, *item.clone()));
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
            if rows.iter().any(|(_, pair, ..)| pair.is_some()) {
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
            for (row, pair, keys, ty, origin, assignment) in rows {
                let id = paths.list_len(cell).unwrap_or_default();
                sources.rows.insert(id, assignment);
                paths.list_row(cell, (row, pair), keys, ty.ty(), origin, shapes);
            }
            for (row, assignment, input) in forwarded {
                let id = paths.list_len(cell).unwrap_or_default();
                sources.rows.insert(id, assignment);
                sources.forwarded.insert(id, input);
                paths.forwarded_row(cell, row);
            }
            paths.row_sources.insert(cell, sources);
        }
    }
}

// A write can prepend to the previous value of its own setting. The
// first pass keeps both operands with unknown offsets. Revisit calls
// only when the reaching writes prove another complete list layout.
pub(super) fn resolve<'a>(
    program: &Program,
    paths: &mut Paths,
    summaries: &mut BTreeMap<FunctionId, Summary<'a>>,
    written: bool,
    refresh: impl Fn(&Paths) -> BTreeMap<FunctionId, Summary<'a>>,
) -> (Writes, Usage) {
    let collect = |values: &BTreeMap<FunctionId, Summary<'a>>, paths: &Paths| {
        let writes: Writes = values
            .values()
            .flat_map(|s| s.writes.iter().cloned())
            .collect();
        let usage = if written {
            super::super::sequence::usage(program, values, &writes, &paths.boot_set)
        } else {
            Usage::default()
        };
        (writes, usage)
    };
    // A read can be resolved at most once. A cyclic dependency with
    // no complete assignment adds nothing and stops immediately.
    loop {
        let (writes, usage) = collect(summaries, paths);
        if !written || !capture(paths, &writes, &usage) {
            paths.startup_appends.clear();
            paths.stored_appends.clear();
            return (writes, usage);
        }
        *summaries = refresh(paths);
    }
}

fn capture(paths: &mut Paths, writes: &Writes, usage: &Usage) -> bool {
    use super::Sources;
    let mut needed = BTreeMap::<usize, BTreeSet<usize>>::new();
    for (_, source, _) in writes {
        if let Source::Window(_, inner) = source
            && let Source::Cell(cell, None, keys, Some(site)) = inner.as_ref()
            && keys.is_empty()
            && !paths.stored_appends.contains_key(&(*cell, site.addr()))
            && !paths
                .startup_appends
                .get(cell)
                .is_some_and(|seen| seen.contains(&site.addr()))
        {
            needed.entry(*cell).or_default().insert(site.addr());
        }
    }
    if needed.is_empty() {
        return false;
    }
    let mut stores = BTreeMap::<(usize, RowSource), Sources>::new();
    for (cell, source, site) in writes {
        if needed.contains_key(cell) {
            stores
                .entry((*cell, usage.row_store(*cell, *site)))
                .or_default()
                .insert(source.clone());
        }
    }
    // A writer's body records its parameter. Its caller supplies the
    // concrete list at a separate site. Discard the symbolic template
    // only for reads where that exact invocation reaches the getter.
    let mut templates = BTreeMap::new();
    for (cell, _, site) in writes {
        let origin = usage.row_store(*cell, *site);
        let body = RowSource::Store(site.store);
        if origin != body
            && stores.get(&(*cell, body)).is_some_and(|rows| {
                rows.iter()
                    .all(|v| matches!(v, Source::Parameter(_, keys) if keys.is_empty()))
            })
        {
            templates.insert((*cell, origin), body);
        }
    }
    let mut progress = false;
    for (cell, reads) in needed {
        if usage.list_sites(cell).is_none() {
            continue;
        }
        let mut reaching = BTreeMap::<_, BTreeSet<_>>::new();
        for (read, source) in usage.row_reads(cell) {
            if reads.contains(&read) {
                reaching.entry(read).or_default().insert(source);
            }
        }
        for (read, mut sources) in reaching {
            let bodies = sources
                .iter()
                .filter_map(|source| templates.get(&(cell, *source)))
                .copied()
                .collect::<Vec<_>>();
            for body in bodies {
                sources.remove(&body);
            }
            if sources.len() != 1 || usage.deletion_reaches(cell, read) {
                continue;
            }
            let origin = *sources.first().unwrap();
            if origin == RowSource::Startup && paths.initial_atom_len(cell).is_some() {
                paths.startup_appends.entry(cell).or_default().insert(read);
                progress = true;
            } else if let Some(rows) = stores.get(&(cell, origin))
                && complete(rows)
            {
                paths.stored_appends.insert((cell, read), rows.clone());
                progress = true;
            }
        }
    }
    progress
}

// A partial row set could shift every later position. Keep the original
// layout and all alternative values when the write covers every index.
fn complete(rows: &super::Sources) -> bool {
    let mut lengths = BTreeMap::<usize, BTreeSet<usize>>::new();
    for row in rows {
        if matches!(row, Source::ListLength(0)) {
            continue;
        }
        let Source::Values(Some(pos), inner) = row else {
            return false;
        };
        if pos.index >= pos.len {
            return false;
        }
        match inner.as_ref() {
            Source::Stored(ty, _) if ty.ty().is_atom() => (),
            Source::Cell(_, _, keys, _) if keys.is_empty() => (),
            _ => return false,
        }
        lengths.entry(pos.len).or_default().insert(pos.index);
    }
    !rows.is_empty() && lengths.iter().all(|(len, indices)| *len == indices.len())
}
