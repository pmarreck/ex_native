//! A list can have known elements at either end without a known length.
use super::super::super::paths::{Prefix, RowSource};
use super::super::super::sources::Position;
use super::super::sequence::Usage;
use super::super::{FunctionId, LoweredFunction};
use super::{
    BTreeMap, BTreeSet, ExprKind, Paths, Program, Source, Sources, Trace, TypedExpr, Writes,
};
#[derive(Default)]
pub(in super::super) struct Literals {
    pub(in super::super) direct: BTreeMap<*const TypedExpr, Prefix>,
    pub(in super::super) copied: BTreeMap<*const TypedExpr, (usize, *const TypedExpr)>,
}
// Share the writer identity between value propagation and the backwards
// walk over reads. The latter must still visit each intermediate function.
type Functions = BTreeMap<FunctionId, LoweredFunction>;

pub(in super::super) struct Writer<'a> {
    pub(in super::super) store: &'a TypedExpr,
    pub(in super::super) next: Option<&'a FunctionId>,
    owner: &'a LoweredFunction,
    value: Option<&'a TypedExpr>,
}

fn stored(body: &TypedExpr) -> Option<&TypedExpr> {
    let (action, arguments) = match &body.kind {
        ExprKind::EnvironmentCall(call) => (&call.action.kind, call.arguments.as_slice()),
        other => (other, &[][..]),
    };
    let ExprKind::EnvWrite {
        value: Some(value), ..
    } = action
    else {
        return None;
    };
    match value.kind {
        ExprKind::EnvironmentArgument { index, .. } => arguments.get(index),
        _ => Some(value),
    }
}

fn invocation(call: &TypedExpr) -> Option<(&FunctionId, &[TypedExpr])> {
    match &call.kind {
        ExprKind::Call(id, args)
        | ExprKind::TailCall {
            target: id, args, ..
        } => Some((id, args)),
        _ => None,
    }
}

// A local assignment lowers to a single unconditional clause. Only
// follow the bound name when it is the entire argument to the writer.
// No side effects, default, pattern check or list transformation can
// be dropped when skipping the intermediate binding.
fn constructed(f: &LoweredFunction) -> Option<(&FunctionId, &TypedExpr)> {
    let (target, list) = if let ExprKind::Case {
        subjects, clauses, ..
    } = &f.body.kind
    {
        let ([list], [clause]) = (subjects.as_slice(), clauses.as_slice()) else {
            return None;
        };
        let [(v, binding)] = clause.bindings.as_slice() else {
            return None;
        };
        if !clause.checks.is_empty()
            || !clause.guards.is_empty()
            || !matches!(&binding.kind,ExprKind::CaseValue{subject:0,steps} if steps.is_empty())
        {
            return None;
        }
        let (target, [arg]) = invocation(&clause.body)? else {
            return None;
        };
        if !matches!(&arg.kind,ExprKind::Variable(version) if version == v) {
            return None;
        }
        (target, list)
    } else {
        let (target, [list]) = invocation(&f.body)? else {
            return None;
        };
        (target, list)
    };
    let ExprKind::List { items, tail: None } = &list.kind else {
        return None;
    };
    items
        .iter()
        .all(|item| match &item.kind {
            ExprKind::Variable(v) => f.params.iter().any(|(p, _)| p == v),
            ExprKind::Atom(_) => true,
            _ => false,
        })
        .then_some((target, list))
}

pub(in super::super) fn writer<'a>(
    functions: &'a Functions,
    id: &FunctionId,
) -> Option<Writer<'a>> {
    let first = functions.get(id)?;
    let mut f = first;
    let mut seen = BTreeSet::new();
    let mut next = None;
    let mut list = None;
    loop {
        if let Some(value) = stored(&f.body) {
            let (owner, value) = match list {
                None => (f, value),
                Some(actual) if matches!(f.params.as_slice(),[(p,_)] if matches!(value.kind,ExprKind::Variable(v) if v==*p)) => {
                    actual
                }
                _ => break,
            };
            return Some(Writer {
                owner,
                value: Some(value),
                store: &f.body,
                next,
            });
        }
        let target = if let Some((target, args)) = invocation(&f.body)
            && args.len() == f.params.len()
            && args
                .iter()
                .zip(&f.params)
                .all(|(arg, (p, _))| matches!(arg.kind,ExprKind::Variable(v) if v==*p))
        {
            target
        } else if list.is_none()
            && let Some((target, items)) = constructed(f)
        {
            list = Some((f, items));
            target
        } else {
            break;
        };
        if !seen.insert(target) {
            break;
        }
        next.get_or_insert(target);
        let Some(callee) = functions.get(target) else {
            break;
        };
        f = callee;
    }
    Some(Writer {
        owner: first,
        store: &first.body,
        value: stored(&first.body),
        next: None,
    })
}

impl<'a> Trace<'a, '_> {
    pub(in super::super) fn list_heads(
        &mut self,
        expr: &'a TypedExpr,
        values: &Sources,
    ) -> Option<*const TypedExpr> {
        let list = self.literal(expr).unwrap_or(expr);
        let key = std::ptr::from_ref(list);
        let ExprKind::List { items, tail } = &list.kind else {
            let ends = self.appended_ends(list)?;
            self.cons.direct.insert(key, ends);
            return Some(key);
        };
        // Another read of this cell may see a runtime tail and prevent
        // a complete layout for the whole cell. Keep the exact positions
        // of proper literals at the write boundary for that case too.
        if tail.is_none() {
            if let Some(copy) = self.copied_head(items) {
                self.cons.copied.insert(key, copy);
                return Some(key);
            }
            let Some(known) = prefix(values, items.len(), &Sources::new(), self.paths) else {
                self.cons.direct.remove(&key);
                return None;
            };
            self.cons.direct.insert(key, known);
        }
        Some(key)
    }
}

// Save the actual operands before concatenation loses their boundary.
// Even a known getter behind a reverse or drop is a different tail.
pub(in super::super) fn prefix(
    roots: &Sources,
    count: usize,
    suffix: &Sources,
    paths: &Paths,
) -> Option<Prefix> {
    let mut items = vec![Sources::new(); count];
    for source in roots {
        let Source::Values(Some(pos), value) = source else {
            return None;
        };
        if pos.len != count || !atom(value, paths) {
            return None;
        }
        items.get_mut(pos.index)?.insert((**value).clone());
    }
    if items.is_empty() || items.iter().any(Sources::is_empty) {
        return None;
    }
    let rest = match suffix.first() {
        Some(Source::Cell(cell, None, keys, Some(site)))
            if keys.is_empty() && suffix.len() == 1 =>
        {
            Some((*cell, site.addr()))
        }
        _ => None,
    };
    Some(Prefix {
        items,
        rest,
        ..Prefix::default()
    })
}

pub(super) fn include(
    paths: &mut Paths,
    program: &Program,
    usage: &Usage,
    writes: &Writes,
    summaries: &BTreeMap<super::super::FunctionId, super::super::Summary<'_>>,
) {
    let cells: BTreeSet<_> = writes
        .iter()
        .filter_map(|(cell, _, site)| {
            (site.heads.is_some() && !paths.row_sources.contains_key(cell)).then_some(*cell)
        })
        .collect();
    if cells.is_empty() {
        return;
    }
    let mut literals: BTreeMap<_, _> = summaries
        .values()
        .flat_map(|s| s.cons.direct.iter().map(|(&id, head)| (id.addr(), head)))
        .collect();
    let copied: BTreeMap<_, _> = summaries
        .values()
        .flat_map(|s| s.cons.copied.iter().map(|(id, v)| (id.addr(), *v)))
        .collect();
    // A copied head may come from a different, immutable atom list.
    // Keep its original row and setting. No later position transfers.
    // Keep the input row of a head saved before a later assignment.
    // Require a proven startup read for this getter, not merely an
    // initial layout for its setting. Runtime overrides clear that layout.
    let inputs: BTreeSet<_> = copied
        .values()
        .map(|&(cell, _)| cell)
        .filter(|cell| {
            paths.changed_settings.contains(cell)
                && !paths.boot_set.contains(cell)
                && usage.list_sites(*cell).is_some()
                && paths.initial_atom_len(*cell).is_some_and(|len| len > 0)
        })
        .collect();
    let mut saved = BTreeSet::new();
    for cell in inputs {
        let mut reads = usage.saved_reads(cell);
        // A writer can serve several calls. Exclude any read also
        // reachable from an individual invocation of that writer.
        for (read, source) in usage.row_reads(cell) {
            if source != RowSource::Startup {
                reads.remove(&read);
            }
        }
        saved.extend(reads.into_iter().map(|read| (cell, read)));
    }
    let mut startup = BTreeMap::new();
    for (&id, &(cell, site)) in &copied {
        if saved.contains(&(cell, site.addr())) || fixed_atom_row(paths, cell, 0) {
            let first = Source::Cell(cell, Some(Position::Row(0)), Vec::new(), Some(site));
            startup.insert(
                id,
                Prefix {
                    items: vec![Sources::from([first])],
                    ..Prefix::default()
                },
            );
        }
    }
    literals.extend(startup.iter().map(|(&id, prefix)| (id, prefix)));
    let mut by_store = BTreeMap::new();
    let mut concrete = BTreeSet::new();
    let mut bodies = BTreeMap::new();
    let mut specialized = BTreeSet::new();
    for (cell, source, site) in writes {
        if !cells.contains(cell) {
            continue;
        }
        if site
            .caller
            .is_some_and(|caller| usage.forwarded_calls.contains(&(*cell, caller)))
        {
            continue;
        }
        let origin = usage.row_store(*cell, *site);
        let entry = by_store.entry((*cell, origin)).or_insert(site.heads);
        if *entry != site.heads {
            *entry = None;
        }
        if !matches!(source, Source::Parameter(_, keys) if keys.is_empty()) {
            concrete.insert((*cell, origin));
        }
        if origin != RowSource::Store(site.store) {
            if site.heads.is_some() && site.heads == site.caller {
                specialized.insert((*cell, origin));
            }
            bodies.insert((*cell, origin), RowSource::Store(site.store));
        }
    }

    for cell in cells {
        if usage.list_sites(cell).is_none() || paths.list_len(cell).is_none() {
            continue;
        }
        let mut known = BTreeMap::new();
        let mut heads = super::copied::Copies::default();
        let mut reads = BTreeMap::<_, BTreeSet<_>>::new();
        for (read, source) in usage.row_reads(cell) {
            reads.entry(read).or_default().insert(source);
        }
        for (read, mut sources) in reads {
            if usage.deletion_reaches(cell, read) {
                continue;
            }
            let symbolic: Vec<_> = sources
                .iter()
                .filter_map(|s| {
                    bodies.get(&(cell, *s)).filter(|body| {
                        !concrete.contains(&(cell, **body)) || specialized.contains(&(cell, *s))
                    })
                })
                .copied()
                .collect();
            for site in symbolic {
                sources.remove(&site);
            }
            // The body and its invocations may all name the very same
            // literal. Its getter still has to resolve independently.
            // An unknown store, or a second distinct literal, prevents
            // this read from borrowing a single prefix.
            if !copied.is_empty() {
                for source in &sources {
                    let id = by_store
                        .get(&(cell, *source))
                        .copied()
                        .flatten()
                        .map(|id| id.addr());
                    if let Some((input, site)) = id.and_then(|id| copied.get(&id))
                        && *input == cell
                    {
                        heads.link(site.addr(), read);
                    } else {
                        heads.observe(read, id.filter(|id| literals.contains_key(id)));
                    }
                }
            }
            let mut ids = sources
                .iter()
                .map(|source| by_store.get(&(cell, *source)).copied().flatten());
            if let Some(Some(id)) = ids.next()
                && ids.all(|other| other == Some(id))
            {
                known.insert(read, id.addr());
            }
        }
        paths.add_prefixes(cell, known, heads.resolve(), &literals, &program.shapes);
    }
}

// Each resolved writer has a separate demand for every invocation.
// Inspect the stored expression itself. A function returning the same
// elements in another order does not preserve the caller's prefix.
impl<'a> Trace<'a, '_> {
    pub(in super::super) fn writer_argument(
        &mut self,
        writer: &Writer<'_>,
        inputs: &'a [TypedExpr],
        args: &[Sources],
        expr: &TypedExpr,
        site: &mut super::WriteSite,
    ) {
        let f = writer.owner;
        let Some(value) = writer.value else {
            return;
        };
        let parameter = |item: &TypedExpr| {
            let ExprKind::Variable(version) = item.kind else {
                return None;
            };
            f.params.iter().position(|(v, _)| *v == version)
        };
        if let Some(slot) = parameter(value) {
            site.heads = inputs
                .get(slot)
                .zip(args.get(slot))
                .and_then(|(input, values)| self.list_heads(input, values));
            return;
        }
        let ExprKind::List { items, .. } = &value.kind else {
            return;
        };
        // A singleton built from a parameter copies the head at the
        // caller. Key it by the invocation, just like a literal argument.
        if let [item] = items.as_slice()
            && matches!(value.kind, ExprKind::List { tail: None, .. })
            && let Some(actual) = parameter(item).and_then(|slot| inputs.get(slot))
            && let Some(copy) = self.copied_head(std::slice::from_ref(actual))
        {
            let caller = std::ptr::from_ref(expr);
            self.cons.copied.insert(caller, copy);
            site.heads = Some(caller);
            return;
        }
        if !items.iter().any(|item| parameter(item).is_some())
            || !items.iter().all(|v| v.ty.is_atom())
        {
            return;
        }
        let mut choices = Vec::with_capacity(items.len());
        for item in items {
            if let ExprKind::Atom(name) = &item.kind {
                choices.push(Sources::from([self.stored_atom(item, name.clone())]));
                continue;
            }
            let Some(actual) = parameter(item).and_then(|slot| args.get(slot)) else {
                return;
            };
            if actual.is_empty() || !actual.iter().all(|v| atom(v, self.paths)) {
                return;
            }
            choices.push(actual.clone());
        }
        // The body has no concrete row until its caller supplies the
        // argument. Key each substitution by that invocation.
        let caller = std::ptr::from_ref(expr);
        self.cons.direct.insert(
            caller,
            Prefix {
                items: choices,
                ..Prefix::default()
            },
        );
        site.heads = Some(caller);
    }
}

fn atom(value: &Source, paths: &Paths) -> bool {
    match value {
        Source::Stored(ty, _) => ty.ty().is_atom(),
        Source::Cell(_, None, keys, Some(_)) => keys.is_empty(),
        Source::Cell(cell, Some(Position::Row(row)), keys, Some(_)) => {
            keys.is_empty() && fixed_atom_row(paths, *cell, *row)
        }
        _ => false,
    }
}

// A projected row carries the original setting, getter and ordinal.
// Keep it only for a fixed list of atoms. A runtime replacement, map
// field or keyword pair needs its own layout and origin proof.
fn fixed_atom_row(paths: &Paths, cell: usize, row: usize) -> bool {
    !paths.changed_settings.contains(&cell)
        && paths.fixed_length(cell).is_some()
        && paths.initial_atom_len(cell).is_some_and(|len| row < len)
}
