//! Resolve a written keyword value before tracing reads. The joined list
//! element layout loses the association between each key and its value.
//! Reuse call and clause summaries so a helper can supply either one.
use super::super::sources::{Key, Side};
use super::defaults::startup_field;
use super::{ExprKind, Paths, Project, Source, Sources, Trace, TypedExpr};
use crate::analysis::Program;
use std::collections::{BTreeMap, BTreeSet};

// Sort by semantic value before site identity so addresses never decide
// the order of alternative module names in diagnostics.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct WriteSite {
    pub(super) store: *const TypedExpr,
    pub(super) caller: Option<*const TypedExpr>,
}
pub(super) type Writes = BTreeSet<(usize, Source, WriteSite)>;

impl<'a> Trace<'a, '_> {
    pub(super) fn record(&mut self, cell: usize, site: WriteSite, values: Sources) {
        if let Some(writes) = &mut self.writes {
            writes.extend(
                values
                    .into_iter()
                    .filter(|v| !matches!(v, Source::Unknown))
                    .map(|v| (cell, v, site)),
            );
        }
    }

    pub(super) fn write(
        &mut self,
        expr: &'a TypedExpr,
        vars: &BTreeMap<u32, Sources>,
        subjects: &[Sources],
    ) -> bool {
        // The controller stores argument references, while a direct
        // update carries the same expressions inline. Visit each once.
        let (action, arguments) = match &expr.kind {
            ExprKind::EnvironmentCall(call) => (&call.action.kind, call.arguments.as_slice()),
            kind => (kind, &[][..]),
        };
        if !matches!(
            action,
            ExprKind::EnvWrite { .. } | ExprKind::EnvBatchWrite { .. }
        ) {
            return false;
        }
        let inputs: Vec<_> = arguments
            .iter()
            .map(|arg| self.visit(arg, vars, subjects))
            .collect();
        let site = std::ptr::from_ref(expr);
        let mut store = |cell, value: &'a TypedExpr| {
            let actual = match value.kind {
                ExprKind::EnvironmentArgument { index, .. } => &arguments[index],
                _ => value,
            };
            let sources = match value.kind {
                ExprKind::EnvironmentArgument { index, .. } => inputs[index].clone(),
                _ => self.visit(value, vars, subjects),
            };
            if let Some(input) = self.literal(actual)
                && super::calls::direct_getter(input) == Some(cell)
                && matches!(&input.kind,ExprKind::EnvRead { absent, .. }
                    if absent.as_deref().is_none_or(|fallback|matches!(fallback.kind,ExprKind::Raise(..))))
                && matches!(
                    self.shapes.get(input.ty),
                    Some(crate::shapes::Shape::Map(..))
                )
            {
                self.lists
                    .insert((cell, site), super::sequence::List::saved_map());
            } else if let Some(list) = self.literal(actual)
                && let ExprKind::List { items, tail: None } = &list.kind
            {
                let entries = self.entries.get(&std::ptr::from_ref(list));
                self.lists.insert(
                    (cell, site),
                    super::sequence::List::new(items, entries.map(Vec::as_slice)),
                );
            } else if let Some(TypedExpr {
                kind: ExprKind::Map(entries),
                ..
            }) = self.literal(actual)
                && let Some(fields) = super::sequence::List::map(entries)
            {
                self.lists.insert((cell, site), fields);
            } else if let Some(TypedExpr {
                kind: ExprKind::MapPut {
                    map, key, value, ..
                },
                ..
            }) = self.literal(actual)
                && (self.shapes.singleton_atom(key.ty).is_some()
                    || key.ty.is_atom() && (value.ty.is_integer() || value.ty.is_float()))
            {
                // A successful fetch of this same setting forwards all
                // other fields. A default or a read from another setting
                // could instead introduce an unrelated value.
                let inherited = self.literal(map).is_some_and(|input|
                    super::calls::direct_getter(input)==Some(cell)
                    && matches!(&input.kind, ExprKind::EnvRead { absent, .. }
                        if absent.as_deref().is_none_or(|fallback|matches!(fallback.kind,ExprKind::Raise(..)))));
                self.lists.insert(
                    (cell, site),
                    super::sequence::List::map_put(
                        self.shapes.exact_atoms(key.ty).cloned(),
                        inherited,
                        value.ty.is_integer() || value.ty.is_float(),
                    ),
                );
            }
            self.record(
                cell,
                WriteSite {
                    store: std::ptr::from_ref(expr),
                    caller: None,
                },
                sources,
            );
        };
        match action {
            ExprKind::EnvWrite {
                cell,
                value: Some(value),
                ..
            } => store(*cell, value),
            ExprKind::EnvBatchWrite { cells, values, .. } => {
                for ((cell, _), value) in cells.iter().zip(values) {
                    store(*cell, value)
                }
            }
            ExprKind::EnvWrite {
                cell, value: None, ..
            } => {
                // Deleting a setting removes all of its fields.
                self.lists
                    .insert((*cell, site), super::sequence::List::new(&[], None));
            }
            _ => (),
        }
        true
    }
}
pub(super) fn include(program: &mut Program, project: &Project, paths: Paths) -> Paths {
    let cells = &program.application_env;
    let shapes = &program.shapes;
    let mut startup = BTreeMap::new();
    let mut paths = paths.with_application_writes(cells, shapes, &mut startup);
    let written = cells.iter().any(|cell| cell.written_by_application);
    // Read-only dispatch can project a key through more than one
    // list tail. Bound the offset by every reachable list literal.
    for function in program.functions.values() {
        function.body.walk(&mut |e| {
            if let ExprKind::List { items, tail: None } = &e.kind {
                paths.max_list = paths.max_list.max(items.len());
            }
        });
    }
    if !written && program.local_dispatch.uses.is_empty() {
        return paths;
    }
    let summaries = super::summary::summaries(shapes, &program.functions, &paths, Some(project));
    let writes: Writes = summaries
        .values()
        .flat_map(|s| s.writes.iter().cloned())
        .collect();
    let usage = if written {
        super::sequence::usage(program, &summaries, &writes)
    } else {
        Default::default()
    };
    let mut guarded_fallbacks = BTreeSet::new();
    let dispatch = &mut program.local_dispatch;
    if written || !dispatch.uses.is_empty() {
        for summary in summaries.values() {
            for (source, (owner, site)) in summary.receivers.keys() {
                if let Source::Stored(_, Some(origin)) = source
                    && (dispatch
                        .uses
                        .get(&((*owner).clone(), (*site).to_owned()))
                        .is_some_and(|names| names.contains(&origin.name))
                        || origin.map_default.as_ref().is_some_and(|lookup| {
                            let cell = lookup.cell;
                            lookup.keys.as_ref().map_or_else(
                                || cells[cell].written_by_application,
                                |keys| {
                                    keys.iter().any(|key| {
                                        (lookup.atom_guard
                                            && usage.numeric_hit(cell, key, lookup.read))
                                            || usage.can_remove(cell, key, lookup.read)
                                            || startup_field(
                                                &cells[cell],
                                                key,
                                                shapes,
                                                usage.sees_startup(cell, lookup.read),
                                                lookup.atom_guard,
                                            ) == Some(false)
                                    })
                                },
                            )
                        }))
                {
                    if let Some(lookup) = &origin.map_default
                        && lookup.atom_guard
                        && let Some(keys) = &lookup.keys
                    {
                        for key in keys {
                            if usage.numeric_hit(lookup.cell, key, lookup.read) {
                                guarded_fallbacks.insert((
                                    lookup.cell,
                                    (*owner).clone(),
                                    (*site).to_owned(),
                                    vec![key.clone()],
                                ));
                            }
                        }
                    }
                    dispatch.origins.insert(*origin.clone());
                }
            }
        }
    }
    if !written {
        return paths;
    }

    let mut dynamic = Vec::new();
    let mut duplicates = Vec::new();
    let mut copied = BTreeSet::new();
    for (cell, source, _) in &writes {
        if let Some(input) = source.copied_cell() {
            copied.insert(input);
            paths
                .copies
                .entry(*cell)
                .or_default()
                .insert(source.clone());
        }
    }

    let mut restored = BTreeSet::new();
    paths.replace_defaults(usage.replacements(&writes, &copied, &paths, &mut restored));
    paths.replace_defaults(usage.inserted.clone());
    paths.replace_defaults(
        usage
            .atom_stores
            .keys()
            .map(|&cell| (cell, Vec::new()))
            .collect(),
    );
    for (&cell, values) in &usage.atom_stores {
        for &ty in values {
            paths.written_value(cell, Vec::new(), ty, shapes, &mut Vec::new());
        }
    }
    program.local_dispatch.origins.retain(|origin| {
        !origin.map_default.as_ref().is_some_and(|lookup| {
            // The default is dead only if every possible key is present.
            let cell = lookup.cell;
            lookup.keys.as_ref().is_some_and(|keys| {
                keys.iter().all(|key| {
                    if lookup.atom_guard && usage.numeric_hit(cell, key, lookup.read) {
                        return false;
                    }
                    (!usage.can_remove(cell, key, lookup.read)
                        && startup_field(&cells[cell], key, shapes, false, lookup.atom_guard)
                            == Some(true))
                        || usage.always_inserts(cell, key, lookup.read)
                })
            })
        })
    });
    for cell in 0..cells.len() {
        let Some((sites, keep_startup)) = usage.list_sites(cell) else {
            continue;
        };
        if copied.contains(&cell) {
            continue;
        }
        if sites.is_empty() {
            // No assignment can reach a receiver. A snapshot taken
            // before the write still has the original keyword order.
            if let Some(order) = startup.remove(&cell) {
                paths.restore_order(cell, order);
            }
            continue;
        }
        let mut assigned = BTreeSet::new();
        let mut rows = BTreeSet::new();
        for (target, source, site) in &writes {
            if cell == *target
                && sites.contains(&site.store)
                && usage.allows(cell, *site, Side::Both)
                && let Source::Values(side, row, item) = source
                && let Source::Stored(ty, origin) = item.as_ref()
            {
                assigned.insert(site.store);
                rows.insert((*side, *row, *ty, origin.as_deref().cloned()));
            }
        }
        if &assigned == sites {
            paths.replace_rows(cell, keep_startup);
            for (side, row, ty, origin) in rows {
                paths.list_row(cell, side, row, ty.ty(), origin, shapes);
            }
        }
    }
    for (cell, source, site) in &writes {
        if !cells[*cell].written_by_application {
            continue;
        }
        // The whole setting can itself be the callback. Its value type
        // has already contributed to the root leaf. Preserve the source
        // location as we do for a written keyword or map member.
        if let Source::Stored(_, Some(origin)) = source
            && usage.allows(*cell, *site, Side::Both)
        {
            paths
                .origins
                .entry((*cell, Vec::new()))
                .or_default()
                .insert(*origin.clone());
        }
        let mut keys = Vec::new();
        let mut leaf = source;
        let mut side = Side::Both;
        while let Source::Member(key, _, next, endpoint) = leaf {
            if *endpoint != Side::Both {
                side = *endpoint;
            }
            keys.push(key);
            leaf = next;
        }
        // The iteration view must not supply an ordinary first or last
        // lookup, even when this is the first witness for the field.
        if side == Side::Each && !usage.allows(*cell, *site, side) {
            continue;
        }
        // Parameter keys and values are instantiated at their call sites.
        if !keys.is_empty()
            && let Source::Stored(ty, origin) = leaf
        {
            if let Some(names) = keys
                .iter()
                .map(|k| match k {
                    Key::Literal(s) => Some(s.clone()),
                    _ => None,
                })
                .collect::<Option<Vec<_>>>()
            {
                // A last-only value still needs a key path for the collector.
                // Without an initial field keep both endpoints as witnesses.
                // All copies can precede the first write. In that
                // case a later literal cannot supply any copied field.
                // A map update copies other fields. When the replacement
                // proof excluded all copies of this field, honor the
                // actual reads between writes to that same field.
                if (!copied.contains(cell)
                    || paths.replaced.contains(&(*cell, names.clone()))
                    || usage
                        .list_sites(*cell)
                        .is_some_and(|(sites, _)| sites.is_empty()))
                    && (!usage.reads(*cell, *site, &names) || !usage.allows(*cell, *site, side))
                    && (paths.replaced.contains(&(*cell, names.clone()))
                        || paths.has_field(*cell, &names))
                {
                    continue;
                }
                if let Some(atom) = origin {
                    paths
                        .origins
                        .entry((*cell, names.clone()))
                        .or_default()
                        .insert(atom.as_ref().clone());
                }
                if matches!(side, Side::Both | Side::Each) {
                    paths.written_value(*cell, names, ty.ty(), shapes, &mut Vec::new());
                } else {
                    duplicates.push((*cell, names, ty.ty(), side));
                }
            } else if !keys.iter().any(|k| matches!(k, Key::Parameter(_))) {
                dynamic.push((*cell, keys, leaf, *site));
            }
        }
    }
    // A computed atom can hit a field even if the startup configuration
    // never mentioned it. Include paths named only at the consumer.
    if !dynamic.is_empty() {
        let mut candidates = paths.application_fields();
        candidates.extend(paths.replaced.iter().cloned());
        for summary in summaries.values() {
            for (source, _) in summary.receivers.keys() {
                if let Source::Cell(cell, _, path, _) = source
                    && let Some(names) =
                        path.iter().map(|k| k.literal()).collect::<Option<Vec<_>>>()
                {
                    candidates.insert((*cell, names));
                }
            }
        }
        for (cell, keys, leaf, site) in dynamic {
            let Source::Stored(ty, origin) = leaf else {
                unreachable!()
            };
            for (candidate, names) in &candidates {
                if cell == *candidate
                    && keys.len() == names.len()
                    && keys.iter().zip(names).all(|(k, n)| match k {
                        Key::Literal(s) => s == n,
                        Key::Any => true,
                        Key::Parameter(_) => false,
                    })
                {
                    if (!copied.contains(&cell) || usage.inserted.contains(&(cell, names.clone())))
                        && (!usage.reads(cell, site, names)
                            || !usage.selects(cell, site, names, leaf))
                    {
                        continue;
                    }
                    if let Some(atom) = origin {
                        paths
                            .origins
                            .entry((cell, names.clone()))
                            .or_default()
                            .insert(atom.as_ref().clone());
                    }
                    paths.written_value(cell, names.clone(), ty.ty(), shapes, &mut Vec::new());
                }
            }
        }
    }
    // Ordinary writes can run conditionally. Both projections also
    // include startup values and writes with only one occurrence.
    for (cell, names, ty, side) in &duplicates {
        if *side == Side::Last {
            paths.collect_last(*cell, names, *ty, shapes);
        }
    }
    for (cell, names, ty, side) in &duplicates {
        if *side == Side::First {
            paths.written_value(*cell, names.clone(), *ty, shapes, &mut Vec::new());
        }
    }
    // A last-only read still needs a path after the startup field was removed.
    for (cell, names, ty, _) in duplicates {
        if !paths.has_field(cell, &names) {
            paths.written_value(cell, names, ty, shapes, &mut Vec::new());
        }
    }
    if !restored.is_empty() {
        let startup = Paths::from_cells(cells).hydrate(cells, project.runtime_writes.iter());
        paths.restore_fields(startup, &restored);
    }
    // A present numeric value cannot reach dispatch through is_atom/1.
    // Require the fallback to reach this exact use, and the old atom
    // to be dead. Other callers still need their own receiver proofs.
    for (cell, owner, site, keys) in guarded_fallbacks {
        if paths.replaced.contains(&(cell, keys.clone()))
            && !paths.has_field(cell, &keys)
            && let Some(proof) = program.application_env[cell]
                .deferred_server_modules
                .get_mut(&(owner, site, keys))
        {
            proof.verified = true;
        }
    }
    // A field introduced after the last read or omitted by every
    // replacement has no receiver row. Only a default can return.
    for field @ (cell, names) in &paths.replaced {
        if let [key] = names.as_slice()
            && (usage.inserted.contains(field) || usage.always_omits(*cell, key))
            && !paths.has_field(*cell, names)
        {
            for ((_, _, name), proof) in &mut program.application_env[*cell].deferred_server_modules
            {
                if name.as_slice() == std::slice::from_ref(key) {
                    proof.verified = true;
                }
            }
        }
    }
    paths
}

// Fold in both directions only for lists containing repeated literal
// atom keys. Retain the endpoints through parameter substitution.
pub(super) fn duplicates(
    entries: &[(Sources, Sources)],
    layout: crate::shapes::TypeKey,
    roots: &mut Sources,
) {
    let mut seen = BTreeSet::new();
    let mut repeated = BTreeSet::new();
    for (keys, _) in entries {
        let Some(Source::Stored(_, origin)) = keys.first().filter(|_| keys.len() == 1) else {
            continue;
        };
        let Some(site) = origin else { continue };
        let name = &site.name;
        if !seen.insert(name) {
            repeated.insert(name);
        }
    }
    if repeated.is_empty() {
        return;
    }
    let duplicate = |value: &Source| matches!(value, Source::Member(Key::Literal(name), ..) if repeated.contains(name));
    let mut last = Sources::new();
    for (keys, fields) in entries {
        // The list can arrive through an argument or contain one. Carry
        // every row through the same substitution as the endpoints.
        roots.extend(
            super::insert(Sources::new(), keys, fields.clone(), layout)
                .into_iter()
                .filter(duplicate)
                .map(|v| v.on_side(Side::Each)),
        );
        last = super::insert(last, keys, fields.clone(), layout);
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
