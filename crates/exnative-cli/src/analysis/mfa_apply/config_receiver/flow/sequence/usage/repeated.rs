//! A successful Map.put followed by a fetch through the same variable
//! excludes startup values even when the atom is unknown. Require a
//! single ordered chain of updates to the current map. A second variable
//! may alias the first at runtime, so keep both inserted values.
use super::super::super::super::sources::{Key, Side};
use super::super::super::calls::direct_getter;
use super::super::{BTreeMap, BTreeSet, ExprKind, Program, Site, Source, TypedExpr, Writes};

#[derive(Default)]
pub(super) struct Counts {
    accesses: BTreeMap<usize, usize>,
    batch: BTreeSet<usize>,
    uses: BTreeMap<u32, usize>,
}

impl Counts {
    pub(super) fn record(&mut self, expr: &TypedExpr, entry: bool) {
        match &expr.kind {
            ExprKind::EnvRead { cell, .. } | ExprKind::EnvWrite { cell, .. } => {
                *self.accesses.entry(*cell).or_default() += 1
            }
            ExprKind::EnvBatchWrite { cells, .. } => {
                self.batch.extend(cells.iter().map(|(c, _)| *c))
            }
            ExprKind::Variable(v) if entry => *self.uses.entry(*v).or_default() += 1,
            _ => (),
        }
    }
}

#[derive(Default)]
struct Chain {
    cell: usize,
    keys: BTreeMap<u32, usize>,
    // Full replacement cuts off every preceding source. It does not
    // prove that a lookup through an arbitrary variable will succeed.
    replacement: Option<usize>,
    order: Vec<(Site, Option<Source>)>,
    fields: BTreeMap<Site, Vec<(u32, super::super::super::Sources)>>,
    observed: Vec<std::ops::Range<usize>>,
    aliases: BTreeMap<u32, u32>,
    used: BTreeSet<u32>,
    bindings: BTreeSet<u32>,
    snapshots: BTreeMap<u32, (usize, usize)>,
    present: BTreeSet<usize>,
    stores: BTreeSet<Site>,
    accesses: usize,
}

pub(super) fn record(
    program: &Program,
    counts: &Counts,
    cell: usize,
    writes: &Writes,
    lists: &BTreeMap<(usize, Site), &super::super::List>,
    usage: &mut super::Usage,
) -> Option<()> {
    let mut chain = Chain {
        cell,
        ..Chain::default()
    };
    for (target, source, site) in writes {
        if *target == cell
            && site.caller.is_none()
            && let Source::Member(field, _, leaf, Side::Both) = source
            && matches!(field.key, Key::Any)
            && matches!(leaf.as_ref(), Source::Stored(..))
        {
            chain.stores.insert(site.store);
            if let Some(list) = lists.get(&(cell, site.store))
                && !list.bindings.is_empty()
            {
                chain
                    .fields
                    .entry(site.store)
                    .or_insert_with(|| list.bindings.clone());
            }
        }
    }
    if chain.stores.is_empty() {
        return None;
    }
    let accesses = *counts.accesses.get(&cell)?;
    if counts.batch.contains(&cell) {
        return None;
    }
    chain.visit(&program.functions.get(&program.entry)?.body)?;
    if !chain.snapshots.is_empty()
        || chain.used.iter().any(|v| counts.uses.get(v) != Some(&1))
        || chain.accesses != accesses
        || chain.observed.is_empty()
        || !chain.stores.is_empty()
    {
        return None;
    }
    let mut intervals = chain.observed.into_iter().peekable();
    let mut dead = BTreeSet::new();
    let mut live = BTreeSet::new();
    for (index, store) in chain.order.into_iter().enumerate() {
        if intervals.peek().is_some_and(|range| range.end <= index) {
            intervals.next();
        }
        if intervals.peek().is_none_or(|range| range.start > index) {
            dead.insert(store);
        } else {
            live.insert(store);
        }
    }
    dead.retain(|source| !live.contains(source));
    usage.obsolete_updates.extend(dead);
    usage.repeated_keys.insert(cell, chain.present);
    Some(())
}

impl Chain {
    fn key(&self, v: u32) -> u32 {
        *self.aliases.get(&v).unwrap_or(&v)
    }

    // Only fetches of the current map qualify. A map held across a
    // store could restore an older value and invalidate the proof.
    fn current(&mut self, map: &TypedExpr) -> Option<usize> {
        if direct_getter(map) == Some(self.cell) {
            self.accesses += 1;
            return Some(std::ptr::from_ref(map).addr());
        }
        let ExprKind::Variable(v) = map.kind else {
            return None;
        };
        // Keep stale snapshots outstanding so the final check rejects
        // the entire proof even if a different read matched.
        let &(version, read) = self.snapshots.get(&v)?;
        if version != self.order.len() {
            return None;
        }
        self.snapshots.remove(&v);
        Some(read)
    }

    fn observe(&mut self, map: &TypedExpr, key: &TypedExpr) -> Option<()> {
        let ExprKind::Variable(v) = key.kind else {
            return None;
        };
        let inserted = self.keys.get(&self.key(v)).copied();
        let mut start = inserted.or(self.replacement)?;
        let read = self.current(map)?;
        if inserted.is_some() {
            self.present.insert(read);
        }
        // A fetch sees the last write to this binding or a later
        // write to a possible alias. Merge overlapping ranges once.
        while self.observed.last().is_some_and(|r| r.end >= start) {
            start = start.min(self.observed.pop()?.start);
        }
        self.observed.push(start..self.order.len());
        Some(())
    }

    // Only visit eager operands of a call. A closure body can run
    // after a later store. Unaccounted accesses or nested stores
    // invalidate the proof during the final count.
    fn operand(&mut self, expr: &TypedExpr) {
        if let Some((map, key)) = projection(expr) {
            self.observe(map, key);
        } else if matches!(
            expr.kind,
            ExprKind::Case { .. }
                | ExprKind::Call(..)
                | ExprKind::TailCall { .. }
                | ExprKind::Puts(..)
                | ExprKind::Tuple(..)
                | ExprKind::InspectValue { .. }
                | ExprKind::InspectScalar(_)
        ) {
            // children() on a case returns only the subjects.
            for input in expr.children() {
                self.operand(input);
            }
        }
    }

    fn visit(&mut self, expr: &TypedExpr) -> Option<()> {
        if let Some((map, key)) = projection(expr) {
            self.observe(map, key);
            return Some(());
        }
        match &expr.kind {
            ExprKind::Block(items) => {
                for item in items {
                    self.visit(item)?;
                }
            }
            ExprKind::Case {
                subjects, clauses, ..
            } if clauses.len() == 1 => {
                let clause = &clauses[0];
                for (v, _) in &clause.bindings {
                    if !self.bindings.insert(*v) {
                        return None;
                    }
                }
                for (v, value) in &clause.bindings {
                    if let ExprKind::CaseValue { subject, steps } = &value.kind
                        && steps.is_empty()
                        && let ExprKind::Variable(other) = subjects[*subject].kind
                    {
                        let key = self.key(other);
                        self.aliases.insert(*v, key);
                    }
                }
                // A match such as nil = Application.get_env(...) checks
                // the old value without returning it or binding a name.
                // Its tests still run. An escaping snapshot must count
                // against the proof even if it precedes the first write.
                if let [input] = subjects.as_slice()
                    && direct_getter(input) == Some(self.cell)
                    && matches!(
                        expr.kind,
                        ExprKind::Case {
                            failure: crate::analysis::MatchFailure::Assignment(_),
                            ..
                        }
                    )
                    && clause.bindings.is_empty()
                    && clause.guards.is_empty()
                    && !matches!(clause.body.kind, ExprKind::CaseValue { .. })
                {
                    self.accesses += 1;
                } else if let Some((version, input)) = super::bound_map_input(expr)
                    && direct_getter(input) == Some(self.cell)
                {
                    self.used.insert(version);
                    self.snapshots.insert(
                        version,
                        (self.order.len(), std::ptr::from_ref(input).addr()),
                    );
                    self.accesses += 1;
                } else {
                    for input in subjects {
                        self.visit(input)?;
                    }
                }
                self.visit(&clause.body)?;
            }
            _ if self.stores.contains(&std::ptr::from_ref(expr)) => {
                let site = std::ptr::from_ref(expr);
                if let Some(entries) = self.fields.remove(&site) {
                    // A full map resets the prior keys. Expand its fields
                    // in order so a known final key masks earlier aliases.
                    self.keys.clear();
                    self.replacement = Some(self.order.len());
                    self.stores.remove(&site);
                    for (v, fields) in entries {
                        self.keys.insert(self.key(v), self.order.len());
                        self.order
                            .extend(fields.into_iter().map(|field| (site, Some(field))));
                    }
                    self.accesses += 1;
                    return Some(());
                }
                let actual = stored_value(expr, self.cell)?;
                let ExprKind::MapPut { map, key, .. } = &actual.kind else {
                    return None;
                };
                let ExprKind::Variable(v) = key.kind else {
                    return None;
                };
                self.current(map)?;
                self.stores.remove(&std::ptr::from_ref(expr));
                self.keys.insert(self.key(v), self.order.len());
                self.order.push((site, None));
                self.accesses += 1;
            }
            _ if literal_replacement(expr, self.cell) => {
                self.keys.clear();
                // Even an empty map advances the version tracked by
                // snapshots. Literal fields are validated separately.
                self.replacement = Some(self.order.len());
                self.order.push((std::ptr::from_ref(expr), None));
                self.accesses += 1;
            }
            _ if !self.keys.is_empty() || self.replacement.is_some() => self.operand(expr),
            _ => (),
        }
        Some(())
    }
}

fn stored_value(expr: &TypedExpr, cell: usize) -> Option<&TypedExpr> {
    let (action, args) = match &expr.kind {
        ExprKind::EnvironmentCall(call) => (&call.action.kind, call.arguments.as_slice()),
        kind => (kind, &[][..]),
    };
    let ExprKind::EnvWrite {
        cell: target,
        value: Some(value),
        ..
    } = action
    else {
        return None;
    };
    if *target != cell {
        return None;
    }
    Some(match value.kind {
        ExprKind::EnvironmentArgument { index, .. } => &args[index],
        _ => value,
    })
}

fn literal_replacement(expr: &TypedExpr, cell: usize) -> bool {
    stored_value(expr,cell).is_some_and(|actual| matches!(&actual.kind,ExprKind::Map(entries) if entries.iter().all(|(k,_)| matches!(k.kind,ExprKind::Atom(_)))))
}

// :maps.get/3 evaluates key, map and default in Erlang order. Follow
// the lowering's projection of those operands without reordering them.
fn projection(expr: &TypedExpr) -> Option<(&TypedExpr, &TypedExpr)> {
    match &expr.kind {
        ExprKind::MapGet { map, key, .. }
        | ExprKind::MapGetRequired { map, key, .. }
        | ExprKind::MapFetch { map, key, .. } => Some((map, key)),
        ExprKind::Case {
            subjects, clauses, ..
        } => {
            let [clause] = clauses.as_slice() else {
                return None;
            };
            let [key, map, _] = subjects.as_slice() else {
                return None;
            };
            let ExprKind::MapGet {
                map: m,
                key: k,
                default: Some(d),
                ..
            } = &clause.body.kind
            else {
                return None;
            };
            let plain = |expr: &TypedExpr, index| matches!(&expr.kind,ExprKind::CaseValue {subject,steps} if *subject == index && steps.is_empty());
            (clause.bindings.is_empty()
                && clause.guards.is_empty()
                && clause.checks.is_empty()
                && plain(k, 0)
                && plain(m, 1)
                && plain(d, 2))
            .then_some((map, key))
        }
        _ => None,
    }
}
