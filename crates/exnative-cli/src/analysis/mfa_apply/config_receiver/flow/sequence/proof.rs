//! Determine which functions can access one setting. Accept an ordering
//! proof only if every relevant function is covered by the final walk.
use super::{
    BTreeMap, BTreeSet, Demand, ExprKind, FunctionId, Program, Proof, Site, Usage, entry,
    observations, recursion,
};
impl<'a> Proof<'a> {
    pub(super) fn run(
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
            || program.on_load.iter().any(|id| relevant.contains(id))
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
}
