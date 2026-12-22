//! Solve recursive calls by growing the demands that cross each back edge.
//! A continuation is part of the key because two callers can read different
//! fields after the same recursive writer returns.
use super::{BTreeMap, BTreeSet, Demand, FunctionId, Proof, Usage};

type Context = (FunctionId, Demand);

#[derive(Default)]
pub(super) struct Cycles {
    active: BTreeSet<Context>,
    estimates: BTreeMap<Context, Demand>,
    changed: bool,
}

impl Cycles {
    pub(super) fn enter(&mut self, key: &Context) -> Option<Demand> {
        if self.active.insert(key.clone()) {
            return None;
        }
        Some(self.estimates.entry(key.clone()).or_default().clone())
    }

    pub(super) fn leave(&mut self, key: &Context, before: &Demand) {
        self.active.remove(key);
        if let Some(estimate) = self.estimates.get_mut(key) {
            // A write kills all later reads. Other transfers only add
            // demands from the finite set of reads in the program.
            let previous = estimate.clone();
            estimate.add(before.clone());
            self.changed |= *estimate != previous;
        }
    }
}

impl Proof<'_> {
    pub(super) fn solve(&mut self) -> Option<Demand> {
        loop {
            let startup = self.call(&self.program.entry, Demand::default())?;
            if !self.recursion.changed {
                return Some(startup);
            }
            // Only keep coverage and write sites from the converged walk.
            self.recursion.changed = false;
            self.cache.clear();
            self.writes = Usage::default();
        }
    }
}
