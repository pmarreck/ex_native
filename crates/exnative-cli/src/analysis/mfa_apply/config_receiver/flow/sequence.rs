//! A whole-cell write replaces the previous value. Walk straight-line
//! code backwards to find which reads can still see each write. Read
//! identity follows the snapshot, even if dispatch happens much later.
use super::super::sources::{Position, Selection, Side};
use super::{ExprKind, FunctionId, Source, Summary, TypedExpr, writes::Writes};
use crate::analysis::Program;
use std::collections::{BTreeMap, BTreeSet};

type Site = *const TypedExpr;
// The same batch expression can write several distinct settings. Preserve
// each complete list even if it has no members to trace through a call.
mod list;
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
    unknown: bool,
}
impl Demand {
    const BOTH: Self = Self {
        first: true,
        last: true,
        every: false,
        unknown: true,
        fields: BTreeSet::new(),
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
    }
}

#[derive(Default)]
pub(super) struct Usage {
    demand: BTreeMap<(usize, Site), Demand>,
    calls: BTreeMap<(usize, Site), Demand>,
    reaching: BTreeMap<usize, BTreeSet<Site>>,
    lists: Lists,
    iterated: BTreeSet<usize>,
    startup: BTreeMap<usize, Demand>,
}
impl Usage {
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

pub(super) fn usage(
    program: &Program,
    summaries: &BTreeMap<FunctionId, Summary<'_>>,
    writes: &Writes,
) -> Usage {
    let lists: BTreeMap<_, _> = summaries
        .values()
        .flat_map(|s| s.lists.iter().map(|(&k, v)| (k, v)))
        .collect();
    let candidates: BTreeSet<_> = writes
        .iter()
        .filter_map(|(cell, source, _)| matches!(source, Source::Member(..)).then_some(*cell))
        .chain(lists.keys().map(|(cell, _)| *cell))
        .collect();
    let mut result = Usage::default();
    for cell in candidates {
        let keywords =
            program.application_env[cell]
                .application_writes
                .iter()
                .all(|(key, layout)| {
                    key.is_none()
                        && program
                            .shapes
                            .alternatives(&layout.ty())
                            .iter()
                            .all(|ty| program.shapes.list_element(*ty).is_some())
                });
        let mut reads = BTreeMap::<Site, Demand>::new();
        for summary in summaries.values() {
            for source in summary.receivers.keys() {
                let mut source = source;
                while let Source::Via(inner) = source {
                    source = inner;
                }
                if let Source::Cell(index, position, keys, Some(site)) = source
                    && *index == cell
                {
                    // Symbolic helper keys contribute when a caller
                    // instantiates them, just as in Source::receivers.
                    if keys.iter().any(|key| key.unresolved()) {
                        continue;
                    }
                    let use_at = reads.entry(*site).or_default();
                    if let Some(key) = keys.first() {
                        use_at.fields.insert(key.clone());
                    } else {
                        use_at.unknown = true;
                    }
                    match position {
                        Some(Position::Collected) => use_at.last = true,
                        None => use_at.first = true,
                        Some(Position::Row(_) | Position::Every) => {
                            use_at.first = true;
                            use_at.last = true;
                            use_at.every = true;
                        }
                    }
                }
            }
        }
        if reads.values().any(|usage| usage.every) {
            result.iterated.insert(cell);
        }
        if !reads.is_empty()
            && let Some(proof) = Proof::run(program, cell, reads)
        {
            result.demand.extend(proof.demand.clone());
            result.calls.extend(proof.calls);
            // A literal map can follow a delete. Only apply the replacement
            // proof when every reaching layout has known field names.
            let closed = proof.reaching.get(&cell).is_some_and(|sites| {
                sites.iter().all(|site| {
                    lists
                        .get(&(cell, *site))
                        .is_some_and(|fields| fields.names.is_some())
                })
            });
            if keywords || closed {
                result.reaching.extend(proof.reaching);
                result.startup.extend(proof.startup);
                for &site in proof.demand.keys() {
                    if let Some(&list) = lists.get(&site) {
                        result.lists.insert(site, list.clone());
                    }
                }
            }
        }
    }
    result
}

struct Proof<'a> {
    program: &'a Program,
    cell: usize,
    reads: BTreeMap<Site, Demand>,
    writes: Usage,
    relevant: BTreeSet<FunctionId>,
    active: BTreeSet<FunctionId>,
    cache: BTreeMap<(FunctionId, Demand), Demand>,
}
impl<'a> Proof<'a> {
    fn run(program: &'a Program, cell: usize, reads: BTreeMap<Site, Demand>) -> Option<Usage> {
        let mut relevant = BTreeSet::new();
        let mut callers: BTreeMap<FunctionId, BTreeSet<FunctionId>> = BTreeMap::new();
        let mut escaped = BTreeSet::new();
        let mut unsupported = false;
        for (id, function) in &program.functions {
            function.body.walk(&mut |e| {
                match &e.kind {
                    ExprKind::EnvRead { cell: c, .. } | ExprKind::EnvWrite { cell: c, .. }
                        if *c == cell =>
                    {
                        relevant.insert(id.clone());
                    }
                    ExprKind::Call(callee, _) => {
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
                    ExprKind::TailCall { target, .. } => {
                        escaped.insert(target.clone());
                    }
                    ExprKind::ActorSpawn { .. }
                    | ExprKind::ActorHibernate { .. }
                    | ExprKind::EnvTransition { .. }
                    | ExprKind::EnvironmentSuspend(_) => unsupported = true,
                    _ => (),
                }
                if let Some(
                    crate::shapes::Shape::Function { id, .. }
                    | crate::shapes::Shape::Closure { id, .. },
                ) = program.shapes.get(e.ty)
                {
                    escaped.insert(id.clone());
                }
            });
            if unsupported {
                return None;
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
        if !relevant.is_disjoint(&escaped)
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
            active: BTreeSet::new(),
            cache: BTreeMap::new(),
        };
        let startup = proof.call(&program.entry, Demand::default())?;
        if !startup.unknown {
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
        }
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
        if !self.active.insert(id.clone()) {
            return None;
        }
        let before = self.visit(&self.program.functions.get(id)?.body, after);
        self.active.remove(id);
        let before = before?;
        self.cache.insert(key, before.clone());
        Some(before)
    }
    fn visit(&mut self, e: &TypedExpr, mut after: Demand) -> Option<Demand> {
        let site = std::ptr::from_ref(e);
        match &e.kind {
            ExprKind::Block(items) => {
                for item in items.iter().rev() {
                    after = self.visit(item, after)?;
                }
            }
            ExprKind::Call(id, args) => {
                // A helper whose body is the write itself can be reused.
                // Keep the demand at each invocation separate.
                let mut before = self.call(id, after.clone())?;
                // Visit the getter first to check its children and record
                // coverage. A direct getter has no other relevant effects.
                if let Some(read) = self.reads.get(&site) {
                    before = after.clone();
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
            ExprKind::Case {
                subjects, clauses, ..
            } if clauses.len() == 1 => {
                let clause = &clauses[0];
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
                after = self.visit(&clause.body, after)?;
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
                ExprKind::Call(id, _) => self.relevant.contains(id),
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
