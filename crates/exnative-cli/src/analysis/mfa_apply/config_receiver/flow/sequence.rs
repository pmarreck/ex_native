//! A whole-cell write replaces the previous value. Walk sequential
//! code backwards to find which reads can still see each write. Read
//! identity follows the snapshot, even if dispatch happens much later.
use super::super::sources::{Position, Selection, Side};
use super::{ExprKind, FunctionId, Source, Summary, TypedExpr, writes::Writes};
use crate::analysis::Program;
use std::collections::{BTreeMap, BTreeSet};

type Site = *const TypedExpr;
// The same batch expression can write several distinct settings. Preserve
// each complete list even if it has no members to trace through a call.
mod copies;
mod entry;
mod handlers;
mod insertions;
mod list;
mod observations;
pub(in crate::analysis::mfa_apply::config_receiver) use observations::printed;
mod recursion;
mod replacements;
pub(super) use list::List;
pub(super) type Lists = BTreeMap<(usize, Site), List>;

#[derive(Default, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Demand {
    first: bool,
    last: bool,
    every: bool,
    // Only reads before the first write can observe startup fields.
    fields: BTreeSet<Selection>,
    // Distinguish lookups on snapshots taken on either side of a store.
    snapshots: BTreeSet<usize>,
    unknown: bool,
}
impl Demand {
    const BOTH: Self = Self {
        first: true,
        last: true,
        every: false,
        unknown: true,
        fields: BTreeSet::new(),
        snapshots: BTreeSet::new(),
    };
    fn reads(&self, field: &str) -> bool {
        self.unknown || self.fields.iter().any(|key| key.may_read(field))
    }

    fn add(&mut self, other: Self) {
        self.first |= other.first;
        self.last |= other.last;
        self.every |= other.every;
        self.unknown |= other.unknown;
        self.fields.extend(other.fields);
        self.snapshots.extend(other.snapshots);
    }
}

#[derive(Default)]
pub(super) struct Usage {
    demand: BTreeMap<(usize, Site), Demand>,
    calls: BTreeMap<(usize, Site), Demand>,
    // A store can be shared by several invocations. Record every
    // caller, including arguments without a traceable source.
    inputs: BTreeMap<Site, BTreeSet<(Site, Option<Site>)>>,
    reaching: BTreeMap<usize, BTreeSet<Site>>,
    pub(super) inserted: BTreeSet<(usize, Vec<String>)>,
    pub(super) atom_stores: BTreeMap<usize, Vec<crate::analysis::Type>>,
    pub(super) startup_atoms: BTreeSet<usize>,
    pub(super) atom_copies: BTreeMap<usize, BTreeSet<Source>>,
    pub(super) atom_defaults: BTreeMap<usize, BTreeSet<crate::analysis::app_env::WrittenAtom>>,
    deletes: BTreeSet<Site>,
    lists: Lists,
    iterated: BTreeSet<usize>,
    startup: BTreeMap<usize, Demand>,
    restored_maps: BTreeSet<usize>,
    pub(super) repeated_keys: BTreeMap<usize, BTreeSet<usize>>,
    pub(super) obsolete_updates: BTreeSet<(Site, Option<Source>)>,
}
impl Usage {
    pub(super) fn only_startup(&self, cell: usize, key: &str) -> bool {
        self.startup.get(&cell).is_some_and(|d| {
            d.fields
                .iter()
                .any(|field| field.literal().as_deref() == Some(key))
        }) && self.reaching.get(&cell).is_some_and(|sites| {
            sites.iter().all(|site| {
                self.demand
                    .get(&(cell, *site))
                    .is_some_and(|d| !d.reads(key))
            })
        })
    }

    // Whole-row reads have no field selector and set unknown. Retain
    // startup rows if even one such read can precede the first write.
    pub(super) fn list_sites(&self, cell: usize) -> Option<(&BTreeSet<Site>, bool)> {
        let startup = self.startup.get(&cell)?;
        Some((self.reaching.get(&cell)?, startup.unknown || startup.every))
    }
    fn record(&mut self, cell: usize, expr: &TypedExpr, after: Demand) {
        self.demand
            .entry((cell, std::ptr::from_ref(expr)))
            .or_default()
            .add(after);
    }
    // Read the field at this write only when a later receiver can
    // still see it. A read of another field can use the same getter.
    pub(super) fn reads(
        &self,
        cell: usize,
        site: super::writes::WriteSite,
        names: &[String],
    ) -> bool {
        let Some(key) = names.first() else {
            return true;
        };
        site.caller
            .and_then(|caller| self.calls.get(&(cell, caller)))
            .or_else(|| self.demand.get(&(cell, site.store)))
            .is_none_or(|uses| uses.reads(key))
    }
    pub(super) fn selects(
        &self,
        cell: usize,
        site: super::writes::WriteSite,
        names: &[String],
        value: &Source,
    ) -> bool {
        let [name] = names else {
            return true;
        };
        let key = (cell, site.store);
        let demand = site
            .caller
            .and_then(|caller| self.calls.get(&(cell, caller)))
            .or_else(|| self.demand.get(&key));
        match (self.lists.get(&key), demand) {
            (Some(list), Some(uses)) if !uses.every => list.selects(name, value, uses),
            _ => true,
        }
    }
    pub(super) fn allows(&self, cell: usize, site: super::writes::WriteSite, side: Side) -> bool {
        let Some(uses) = site
            .caller
            .and_then(|caller| self.calls.get(&(cell, caller)))
            .or_else(|| self.demand.get(&(cell, site.store)))
        else {
            return side != Side::Each || self.iterated.contains(&cell);
        };
        match side {
            Side::Each => uses.every,
            Side::Both => uses.first || uses.last,
            Side::First => uses.first,
            Side::Last => uses.last,
        }
    }
}

mod usage;
pub(super) use usage::usage;

struct Proof<'a> {
    program: &'a Program,
    cell: usize,
    reads: BTreeMap<Site, Demand>,
    writes: Usage,
    relevant: BTreeSet<FunctionId>,
    recursion: recursion::Cycles,
    cache: BTreeMap<(FunctionId, Demand), Demand>,
}
impl<'a> Proof<'a> {
    fn run(
        program: &'a Program,
        cell: usize,
        mut reads: BTreeMap<Site, Demand>,
        escaped: &BTreeSet<FunctionId>,
    ) -> Option<Usage> {
        let mut relevant = BTreeSet::new();
        let mut callers: BTreeMap<FunctionId, BTreeSet<FunctionId>> = BTreeMap::new();
        let mut unsupported = false;
        let mut spawned = Vec::new();
        for (id, function) in &program.functions {
            function.body.walk(&mut |e| {
                observations::record(e, cell, &mut reads, program);
                match &e.kind {
                    ExprKind::EnvRead { cell: c, .. } | ExprKind::EnvWrite { cell: c, .. }
                        if *c == cell =>
                    {
                        relevant.insert(id.clone());
                    }
                    ExprKind::Call(callee, args)
                    | ExprKind::TailCall {
                        target: callee,
                        args,
                        ..
                    } if entry::may_enter(program, callee, args) => {
                        callers
                            .entry(callee.clone())
                            .or_default()
                            .insert(id.clone());
                    }
                    ExprKind::EnvBatchWrite { cells, .. }
                        if cells.iter().any(|(c, _)| *c == cell) =>
                    {
                        if cells.iter().filter(|(c, _)| *c == cell).count() == 1 {
                            relevant.insert(id.clone());
                        } else {
                            unsupported = true;
                        }
                    }
                    ExprKind::ActorSpawn { body, .. } => spawned.push(body.as_ref()),
                    ExprKind::ActorHibernate { .. }
                    | ExprKind::EnvTransition { .. }
                    | ExprKind::EnvironmentSuspend(_) => unsupported = true,
                    _ => (),
                }
            });
            if unsupported {
                return None;
            }
        }
        // The generated startup loader runs exactly once before entry.
        // Its writes already contributed to the initial choices. Keep
        // refusing the proof for a loader called from the program, a
        // loader that dispatches through this cell, or a call into a
        // relevant helper (the caller closure below will add it back).
        if let Some(loader) = &program.prelude
            && loader != &program.entry
            && !callers.contains_key(loader)
            && !escaped.contains(loader)
        {
            let mut dispatch = false;
            program.functions.get(loader)?.body.walk(&mut |e| {
                dispatch |= reads.contains_key(&std::ptr::from_ref(e));
            });
            if !dispatch {
                relevant.remove(loader);
            }
        }
        let mut pending = relevant.clone();
        while let Some(id) = pending.pop_first() {
            for caller in callers.get(&id).into_iter().flatten() {
                if relevant.insert(caller.clone()) {
                    pending.insert(caller.clone());
                }
            }
        }
        if !relevant.is_disjoint(escaped)
            || program
                .prelude
                .as_ref()
                .is_some_and(|id| relevant.contains(id))
        {
            return None;
        }
        let mut proof = Self {
            program,
            cell,
            reads,
            writes: Usage::default(),
            relevant,
            recursion: recursion::Cycles::default(),
            cache: BTreeMap::new(),
        };
        // An unrelated worker (for example the Registry owner) cannot
        // observe or modify this setting. Decline the order proof for a
        // child that accesses it either directly or through a callee.
        if spawned.into_iter().any(|body| proof.touches(body)) {
            return None;
        }
        let startup = proof.solve()?;
        proof.writes.startup.insert(cell, startup);
        proof.writes.reaching.insert(
            cell,
            proof
                .writes
                .demand
                .iter()
                .filter_map(|((_, site), usage)| (*usage != Demand::default()).then_some(*site))
                .collect(),
        );
        // A callback or secondary entry may access the same writer with a
        // different continuation. Require coverage of every relevant body.
        let visited: BTreeSet<_> = proof.cache.keys().map(|(id, _)| id.clone()).collect();
        proof.relevant.is_subset(&visited).then_some(proof.writes)
    }
    fn call(&mut self, id: &FunctionId, after: Demand) -> Option<Demand> {
        if !self.relevant.contains(id) {
            return Some(after);
        }
        let key = (id.clone(), after.clone());
        if let Some(before) = self.cache.get(&key) {
            return Some(before.clone());
        }
        if let Some(estimate) = self.recursion.enter(&key) {
            return Some(estimate);
        }
        let before = self.visit(&self.program.functions.get(id)?.body, after)?;
        self.recursion.leave(&key, &before);
        self.cache.insert(key, before.clone());
        Some(before)
    }
    fn visit(&mut self, e: &TypedExpr, mut after: Demand) -> Option<Demand> {
        let site = std::ptr::from_ref(e);
        match &e.kind {
            // A projection evaluates the complete tuple before selecting
            // one field, including calls inside a local OTP registration.
            ExprKind::Project { value, .. } => after = self.visit(value, after)?,
            ExprKind::Block(items) | ExprKind::Tuple(items) => {
                for item in items.iter().rev() {
                    after = self.visit(item, after)?;
                }
            }
            ExprKind::Call(id, args)
            | ExprKind::TailCall {
                target: id, args, ..
            } => {
                // A helper whose body is the write itself can be reused.
                // Keep the demand at each invocation separate.
                let mut before = self.call(id, after.clone())?;
                // A getter can be shared by callers on opposite sides of
                // a write. Replace its conservative demand only when this
                // invocation has a known use (including a proven discard).
                // Keep the effects of arguments, visited below.
                if let Some(read) = self.reads.get(&site) {
                    if let Some(f) = self.program.functions.get(id)
                        && observations::snapshot(&f.body, self.program)
                            .is_some_and(|(cell, _)| cell == self.cell)
                    {
                        before = after.clone();
                    }
                    before.add(read.clone());
                }
                if let Some(f) = self.program.functions.get(id)
                    && self
                        .writes
                        .demand
                        .contains_key(&(self.cell, std::ptr::from_ref(&f.body)))
                {
                    self.writes
                        .calls
                        .entry((self.cell, site))
                        .or_default()
                        .add(after);
                }
                after = before;
                for arg in args.iter().rev() {
                    after = self.visit(arg, after)?;
                }
            }
            ExprKind::Cond(clauses) => {
                // A failed condition flows to the next test. A matching
                // body flows directly to the continuation of the cond.
                let mut rest = Demand::default();
                for (test, body) in super::clauses::conditions(&self.program.shapes, clauses).rev()
                {
                    if let Some(body) = body {
                        rest.add(self.visit(body, after.clone())?);
                    }
                    rest = self.visit(test, rest)?;
                }
                after = rest;
            }
            ExprKind::Case {
                subjects, clauses, ..
            } if !clauses.is_empty() => {
                let mut before = Demand::default();
                for clause in clauses {
                    if clause
                        .checks
                        .iter()
                        .flat_map(|c| c.expressions())
                        .chain(&clause.guards)
                        .chain(clause.bindings.iter().map(|(_, v)| v))
                        .any(|v| self.touches(v))
                    {
                        return None;
                    }
                    before.add(self.visit(&clause.body, after.clone())?);
                }
                after = before;
                for input in subjects.iter().rev() {
                    after = self.visit(input, after)?;
                }
            }
            ExprKind::EnvRead { cell, .. } if *cell == self.cell => {
                if e.children().any(|child| self.touches(child)) {
                    return None;
                }
                after.add(self.reads.get(&site).cloned().unwrap_or(Demand::BOTH));
            }
            ExprKind::EnvWrite { cell, value, .. } if *cell == self.cell => {
                self.writes.record(self.cell, e, after);
                after = Demand::default();
                if let Some(value) = value {
                    after = self.visit(value, after)?;
                }
            }
            ExprKind::EnvBatchWrite { cells, values, .. }
                if cells.iter().any(|(cell, _)| *cell == self.cell) =>
            {
                self.writes.record(self.cell, e, after);
                after = Demand::default();
                for arg in values.iter().rev() {
                    after = self.visit(arg, after)?;
                }
            }
            ExprKind::EnvironmentCall(call)
                if matches!(call.action.kind,ExprKind::EnvWrite{cell,..} if cell==self.cell)
                    || matches!(&call.action.kind,ExprKind::EnvBatchWrite{cells,..} if cells.iter().any(|(cell,_)| *cell == self.cell)) =>
            {
                if call.failures.is_some() || call.deadline.expression().is_some() {
                    return None;
                }
                self.writes.record(self.cell, e, after);
                after = Demand::default();
                for arg in call.arguments.iter().rev() {
                    after = self.visit(arg, after)?;
                }
            }
            ExprKind::TryHandle {
                body,
                success,
                rescues,
                caught,
            } => {
                let mut handlers = Demand::default();
                for handler in rescues
                    .iter()
                    .map(|r| &r.body)
                    .chain(caught.iter().map(|(_, h)| h.as_ref()))
                {
                    handlers.add(self.visit(handler, after.clone())?);
                }
                let normal = match success {
                    Some(success) => self.visit(success, after)?,
                    None => Demand::default(),
                };
                after = self.protected(body, normal, &handlers)?;
            }
            // Without a deadline, start waits for init/1. Other callbacks
            // may run concurrently, so require them and any directory
            // callbacks to leave this setting alone. Keep the pre-start
            // demand for a skipped init. If a later read could observe a
            // partial update on failure, protected declines the proof.
            ExprKind::GenServerStart(plan)
                if plan.options.timeout.as_ref().is_none_or(
                    |timeout| matches!(&timeout.kind, ExprKind::Atom(name) if name == "infinity"),
                ) && e.children().all(|child| {
                    std::ptr::eq(child, &plan.init)
                        || std::ptr::eq(child, &plan.argument)
                        || plan
                            .options
                            .name
                            .as_ref()
                            .is_some_and(|name| std::ptr::eq(child, name))
                        || !self.touches(child)
                }) =>
            {
                let before_init = self.protected(&plan.init, after.clone(), &after)?;
                after.add(before_init);
                // Walk backwards. Erlang passes registration first,
                // while Elixir evaluates the name option after the argument.
                if !plan.otp
                    && let Some(name) = &plan.options.name
                {
                    after = self.visit(name, after)?;
                }
                after = self.visit(&plan.argument, after)?;
                if plan.otp
                    && let Some(name) = &plan.options.name
                {
                    after = self.visit(name, after)?;
                }
            }
            ExprKind::ListAccess(_, value) => after = self.visit(value, after)?,
            ExprKind::ListEndpoint { list, default, .. } => {
                // List.first/2 and List.last/2 evaluate both arguments,
                // even when there is an element. Visit in reverse order.
                if let Some(fallback) = default {
                    after = self.visit(fallback, after)?;
                }
                after = self.visit(list, after)?;
            }
            ExprKind::ForReduce {
                source,
                initial,
                body,
                ..
            } => {
                // The first generator runs before the reducer seed.
                after.add(self.nested_reads(body)?);
                after = self.visit(initial, after)?;
                after = self.visit(source, after)?;
            }
            ExprKind::ForCollect { body, seed, .. } => {
                // The seed and outermost source are evaluated once, even
                // if the loop body never runs. A nested writer inside a
                // repeated body still precludes a straight-line proof.
                if let ExprKind::ForLoop { source, body, .. } = &body.kind {
                    after.add(self.nested_reads(body)?);
                    after = self.visit(source, after)?;
                } else {
                    after.add(self.nested_reads(body)?);
                }
                if let Some(seed) = seed {
                    after = self.visit(seed, after)?;
                }
            }
            _ => after.add(self.nested_reads(e)?),
        }
        Some(after)
    }

    fn touches(&self, expr: &TypedExpr) -> bool {
        self.nested_reads(expr) != Some(Demand::default())
    }

    // Reads within another expression can occur in any order if the
    // expression cannot write this setting. Count even optional reads.
    // A call that could write it still needs a known evaluation order.
    fn nested_reads(&self, expr: &TypedExpr) -> Option<Demand> {
        let mut demand = Demand::default();
        let mut effect = false;
        expr.walk(&mut |e| {
            effect |= match &e.kind {
                ExprKind::Call(id, args)
                | ExprKind::TailCall {
                    target: id, args, ..
                } => self.relevant.contains(id) && entry::may_enter(self.program, id, args),
                ExprKind::EnvBatchWrite { cells, .. } => cells.iter().any(|(c, _)| *c == self.cell),
                ExprKind::EnvWrite { cell, .. } => *cell == self.cell,
                ExprKind::EnvRead { cell, .. } if *cell == self.cell => {
                    demand.add(
                        self.reads
                            .get(&std::ptr::from_ref(e))
                            .cloned()
                            .unwrap_or(Demand::BOTH),
                    );
                    false
                }
                _ => false,
            }
        });
        (!effect).then_some(demand)
    }
}
