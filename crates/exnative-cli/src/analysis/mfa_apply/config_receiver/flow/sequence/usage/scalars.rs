//! Select atom-valued settings before joining possible callback modules.
use super::super::super::list::Choices;
use super::super::TypedExpr;
use super::{BTreeMap, BTreeSet, Demand, FunctionId, Program, Site, Source, Summary, Usage};

pub(super) fn record(
    result: &mut Usage,
    cell: usize,
    program: &Program,
    proof: &Usage,
    atoms: &BTreeMap<(usize, Site), Choices>,
    summaries: &BTreeMap<FunctionId, Summary<'_>>,
    boot_set: bool,
) {
    let sites = &proof.reaching[&cell];
    let keep = proof
        .startup
        .get(&cell)
        .is_some_and(|d| *d != Demand::default());
    if sites.is_empty() && !keep {
        return;
    }
    // A saved scalar can still see the startup value even if a later
    // assignment replaces it before dispatch. A map or a list needs
    // its own field selection and ordering proof.
    let setting = &program.application_env[cell];
    if (keep || !sites.is_disjoint(&result.deletes))
        && (setting
            .application_writes
            .iter()
            .any(|(key, layout)| key.is_some() || !layout.ty().is_atom())
            || setting
                .initial
                .as_ref()
                .is_some_and(|value| !value.ty.is_atom()))
    {
        return;
    }
    let mut values = Vec::new();
    let mut origins = BTreeSet::new();
    // Without a required startup value, a getter reached before the
    // first application write can choose its default. A conditional
    // runtime.exs assignment cannot establish presence on every path.
    let mut missing = if keep && setting.initial.is_none() && !boot_set {
        proof.startup[&cell].snapshots.clone()
    } else {
        BTreeSet::new()
    };
    for &store in sites {
        if let Some(choices) = atoms.get(&(cell, store)) {
            values.extend_from_slice(choices);
        } else if result.deletes.contains(&store) {
            let reads = &proof.demand[&(cell, store)].snapshots;
            if reads.is_empty() {
                return;
            }
            missing.extend(reads.iter().copied());
        } else {
            return;
        }
    }
    // Match defaults by getter identity. A later getter after a
    // required write cannot expose its default to this read.
    if !missing.is_empty() {
        let mut inputs = BTreeSet::new();
        for (target, source, site) in summaries.values().flat_map(|s| &s.fallbacks) {
            let read = site.store.addr();
            if cell != *target || !missing.contains(&read) {
                continue;
            }
            match source {
                Source::Stored(ty, origin) => {
                    values.push(ty.ty());
                    origins.extend(origin.as_deref().cloned());
                }
                Source::Cell(..) => {
                    inputs.insert(source.clone());
                }
                _ => return,
            }
        }
        // A raising fetch has no fallback value. Its presence must not
        // erase the alternatives of a different getter of this cell.
        if !inputs.is_empty() {
            result.atom_copies.insert(cell, inputs);
        }
    }
    if keep {
        result.startup_atoms.insert(cell);
    }
    if !origins.is_empty() {
        result.atom_defaults.insert(cell, origins);
    }
    result.atom_stores.insert(cell, values);
}

// A source trace can omit an untracked branch. Narrow only unshadowed
// parameter stores, using all call sites and each argument's full type
// when the caller has no proven selection. The ordering proof separately
// excludes escaping functions before record() consumes these choices.
type Input<'a> = (&'a FunctionId, &'a [TypedExpr]);

#[derive(Default)]
pub(super) struct Arguments<'a> {
    inputs: BTreeMap<&'a FunctionId, Vec<Input<'a>>>,
    shadowed: BTreeSet<(&'a FunctionId, u32)>,
    stores: BTreeMap<(&'a FunctionId, usize), Vec<(usize, Site)>>,
}

impl<'a> Arguments<'a> {
    pub(super) fn observe(&mut self, owner: &'a FunctionId, expr: &'a TypedExpr) {
        use super::ExprKind;
        match &expr.kind {
            ExprKind::Call(id, args)
            | ExprKind::TailCall {
                target: id, args, ..
            } => {
                self.inputs.entry(id).or_default().push((owner, args));
            }
            ExprKind::Case { clauses, .. } => {
                for clause in clauses {
                    for (version, _) in &clause.bindings {
                        self.shadowed.insert((owner, *version));
                    }
                }
            }
            _ => (),
        }
    }

    pub(super) fn store(
        &mut self,
        key: (usize, Site),
        id: &'a FunctionId,
        params: &[(u32, crate::analysis::Type)],
        value: &TypedExpr,
    ) {
        if let super::ExprKind::Variable(v) = value.kind
            && let Some(index) = params.iter().position(|(p, _)| *p == v)
        {
            self.stores.entry((id, index)).or_default().push(key);
        }
    }

    pub(super) fn refine(
        self,
        atoms: &mut BTreeMap<(usize, Site), Choices>,
        program: &Program,
        summaries: &BTreeMap<FunctionId, Summary<'_>>,
    ) {
        // Join once per parameter, including when a batch assigns it
        // to several settings. Share the result between those stores.
        'parameter: for ((id, index), stores) in self.stores {
            if *id == program.entry
                || self
                    .shadowed
                    .contains(&(id, program.functions[id].params[index].0))
            {
                continue;
            }
            let Some(calls) = self.inputs.get(id) else {
                continue;
            };
            let mut values = Vec::new();
            let mut refined = false;
            for (caller, args) in calls {
                let Some(arg) = args.get(index).filter(|arg| arg.ty.is_atom()) else {
                    continue 'parameter;
                };
                if let Some(narrow) = summaries[caller].endpoints.get(&std::ptr::from_ref(arg)) {
                    refined = true;
                    values.extend_from_slice(narrow);
                } else {
                    values.push(arg.ty);
                }
            }
            if refined && !values.is_empty() {
                let choices: Choices = values.into();
                for store in stores {
                    atoms.insert(store, choices.clone());
                }
            }
        }
    }
}
