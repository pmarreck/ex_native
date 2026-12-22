//! Resolve the return of a local closure before dispatch needs its
//! callback definitions. Every return must be a captured atom or a
//! required projection from a known map. Final receiver analysis checks the
//! actual reaching values against these provisional branches.
use super::{Analyzer, ExprKind, TypedExpr, written_map::lookup_operands};
use crate::analysis::{
    MatchStep, Target,
    app_env::{CallbackFallback, CallbackInput, CallbackValue, WrittenAtom},
};
use crate::shapes::Shape;
use std::collections::{BTreeMap, BTreeSet};

mod fetch;
mod message;
mod startup;
pub(super) use fetch::{result, selection};

pub(super) type CallbackFields = BTreeMap<(usize, Vec<String>), BTreeSet<String>>;

pub(in crate::analysis) struct CallbackProjection {
    pub(super) fields: CallbackFields,
    pub(super) tags: BTreeSet<String>,
    pub(super) startup_only: BTreeSet<(usize, String)>,
    pub(super) literals: BTreeSet<WrittenAtom>,
    // A default is code at the lookup site. It may legitimately call
    // an unavailable initializer and receive the normal :undef result.
    // The final trace decides whether to mark its source as a receiver.
    pub(super) defaults: BTreeSet<String>,
}

impl Analyzer<'_> {
    // A non-atom startup value cannot pass an atom guard. Later
    // insertions still contribute candidates at the actual read.
    pub(super) fn non_atom_startup(&self, cell: usize, key: &str) -> bool {
        if let Some(map) = self.runtime_map(cell) {
            use crate::direct::BootValue;
            return match map.get(key) {
                Some(BootValue::NonAtom) => true,
                Some(BootValue::Partial { atoms, .. }) => atoms.is_empty(),
                _ => false,
            };
        }
        self.initial_map(cell)
            .and_then(|map| map.get(key))
            .is_some_and(|ty| ty.is_integer() || ty.is_float())
    }

    fn callback_choices(
        &self,
        cell: usize,
        key: &str,
        default: CallbackFallback,
        defaults: &mut BTreeSet<String>,
    ) -> Option<BTreeSet<String>> {
        if let Some(map) = self.runtime_map(cell)
            && let Some(crate::direct::BootValue::Partial {
                atoms, non_atom, ..
            }) = map.get(key)
        {
            // A present non-atom reaches Map.get unchanged. Only an
            // explicit guard can route it to the caller's fallback.
            let guarded = matches!(default, CallbackFallback::AtomGuard(_));
            if *non_atom && !guarded {
                return None;
            }
            match default {
                CallbackFallback::AtomGuard(ty) | CallbackFallback::Value(ty) => {
                    defaults.extend(self.shapes.exact_atoms(ty.ty())?.iter().cloned())
                }
                CallbackFallback::Raise => (),
                CallbackFallback::Nil => return None,
            }
            let (_, mut writes) = self.field_insertions(cell, key, guarded)?;
            writes
                .atoms
                .extend(atoms.iter().map(|(name, _)| name.clone()));
            return Some(writes.atoms);
        }
        if let Some(choices) = self.field_choices(cell, key) {
            // With several missing candidates, choosing an error by
            // name can blame a store made after the snapshot. A source
            // fallback lets the final read analysis diagnose the actual
            // value, even if no configured module can be lowered.
            // A runtime choice may also be unbounded before an
            // assignment. Let the final read proof decide whether that
            // startup value or the written module reaches the call.
            if (choices.atoms.len() > 1 || (choices.unknown && self.runtime_map(cell).is_some()))
                && let CallbackFallback::AtomGuard(ty) | CallbackFallback::Value(ty) = default
                && !choices.atoms.iter().any(|atom| {
                    atom == "erlang"
                        || super::compiled_module(
                            self.project,
                            atom,
                            self.definitions.values().copied(),
                        )
                })
            {
                defaults.extend(self.shapes.exact_atoms(ty.ty())?.iter().cloned());
            }
            return Some(choices.atoms);
        }
        // Keep the path of a computed key even when no field was
        // proven at startup. Dispatch reports the unresolved setting.
        if self
            .runtime_map(cell)
            .is_some_and(|map| matches!(map.get(key), Some(crate::direct::BootValue::Dynamic)))
        {
            return Some(BTreeSet::new());
        }
        // A replacement can drop a startup field, or introduce a new
        // one. Only returning paths contribute a dispatch candidate.
        let mut names = match default {
            CallbackFallback::Raise => BTreeSet::new(),
            CallbackFallback::Nil => return None,
            CallbackFallback::AtomGuard(ty) | CallbackFallback::Value(ty) => {
                let names = self.shapes.exact_atoms(ty.ty())?;
                defaults.extend(names.iter().cloned());
                names.clone()
            }
        };
        let guarded = matches!(default, CallbackFallback::AtomGuard(_));
        if self.callback_has_field(cell, key)? && !(guarded && self.non_atom_startup(cell, key)) {
            if let Some(map) = self.runtime_map(cell) {
                let crate::direct::BootValue::Choices(atoms) = map.get(key)? else {
                    return None;
                };
                names.extend(atoms.iter().map(|(name, _)| name.clone()));
            } else {
                names.extend(self.map_choices(cell, key)?);
            }
        }
        let (_, writes) = self.field_insertions(cell, key, guarded)?;
        names.extend(writes.atoms);
        // Keep the field path when only an unrestricted insertion
        // can supply a value. Dispatch will diagnose that write.
        (writes.unknown || !names.is_empty()).then_some(names)
    }

    fn callback_value(&self, expr: &TypedExpr) -> Option<CallbackValue> {
        if let ExprKind::Variable(version) = expr.kind
            && let Some(CallbackInput::Value(value)) = self
                .stack
                .last()?
                .read_parameters
                .callback_inputs
                .get(&version)
        {
            return Some(value.clone());
        }
        if let Some((map, key, _)) = fetch::operands(expr) {
            let CallbackValue::Map(cell) = self.callback_value(map)? else {
                return None;
            };
            return Some(CallbackValue::Fetched(cell, key.ty.canonical_key()));
        }
        if let Some((pair, default)) = fetch::saved(expr) {
            return self.callback_value(pair)?.payload(default);
        }
        let (map, key) = match fetch::projection(expr).or_else(|| lookup_operands(expr)) {
            Some((map, key, default)) => (map, Some((key.ty.canonical_key(), default))),
            None => (expr, None),
        };
        let (cell, replaced) = self.keyword_snapshot(map)?;
        if !replaced.is_empty() || !self.map_snapshot_type(map.ty) {
            return None;
        }
        Some(match key {
            Some((key, default)) => CallbackValue::Field(cell, key, default),
            None => CallbackValue::Map(cell),
        })
    }

    pub(super) fn callback_input(&self, expr: &TypedExpr) -> Option<CallbackInput> {
        if self.target != Target::Actor || self.env.cells.is_empty() {
            return None;
        }
        if let ExprKind::Variable(version) = expr.kind {
            return self
                .stack
                .last()?
                .read_parameters
                .callback_inputs
                .get(&version)
                .cloned();
        }
        if let ExprKind::Tuple(items) = &expr.kind
            && matches!(self.shapes.get(expr.ty), Some(Shape::Closure { .. }))
        {
            let captured: BTreeMap<_, _> = items
                .iter()
                .enumerate()
                .filter_map(|(i, item)| Some((i, self.callback_value(item)?)))
                .collect();
            return (!captured.is_empty()).then_some(CallbackInput::Captures(captured));
        }
        if let Some(variants) = super::variants::environments(&self.shapes, expr) {
            let mut inputs = Vec::with_capacity(variants.len());
            for value in variants {
                let captures = match self.callback_input(value) {
                    Some(CallbackInput::Captures(fields)) => fields,
                    None => BTreeMap::new(),
                    _ => return None,
                };
                inputs.push(captures);
            }
            return Some(CallbackInput::Variants(inputs));
        }
        self.callback_value(expr).map(CallbackInput::Value)
    }

    pub(in crate::analysis) fn callback_projection(
        &self,
        expr: &TypedExpr,
    ) -> Option<CallbackProjection> {
        // Both invocation forms bind the callee before checking its tag.
        // A projection is useful only if every returning path resolves.
        if let ExprKind::Case {
            subjects,
            clauses,
            failure: crate::analysis::MatchFailure::Unreachable,
            ..
        } = &expr.kind
            && let Some(callee) = subjects.first()
        {
            // Resolve all environments once. Rebuilding or cloning the whole
            // table for each return would make a wide choice quadratic.
            let input = self.callback_input(callee);
            let mut tags = BTreeSet::new();
            let mut fields = CallbackFields::new();
            let mut startup_only = BTreeSet::new();
            let mut literals = BTreeSet::new();
            let mut defaults = BTreeSet::new();
            for clause in clauses {
                if matches!(clause.body.kind, ExprKind::BadArity { .. }) {
                    continue;
                }
                let member = super::variants::invocation_member(&self.shapes, callee, clause)?;
                let projected =
                    self.project_call(input.as_ref(), &clause.body, member, subjects)?;
                for (path, choices) in projected.fields {
                    fields.entry(path).or_default().extend(choices);
                }
                tags.extend(projected.tags);
                startup_only.extend(projected.startup_only);
                literals.extend(projected.literals);
                defaults.extend(projected.defaults);
            }
            return (!fields.is_empty() || !literals.is_empty()).then_some(CallbackProjection {
                fields,
                tags,
                startup_only,
                literals,
                defaults,
            });
        }
        // invoke_values binds the closure once when the call extracts
        // its environment. A capture-free call evaluates it in a block.
        let (callee, call) = match &expr.kind {
            ExprKind::Case {
                subjects, clauses, ..
            } => {
                let ([callee], [clause]) = (subjects.as_slice(), clauses.as_slice()) else {
                    return None;
                };
                if !clause.checks.is_empty()
                    || !clause.guards.is_empty()
                    || !clause.bindings.is_empty()
                {
                    return None;
                }
                (callee, &clause.body)
            }
            ExprKind::Block(items) => {
                let [callee, call] = items.as_slice() else {
                    return None;
                };
                (callee, call)
            }
            _ => return None,
        };
        if !matches!(self.shapes.get(callee.ty), Some(Shape::Closure { .. })) {
            return None;
        }
        self.project_call(self.callback_input(callee).as_ref(), call, None, &[])
    }

    fn project_call(
        &self,
        input: Option<&CallbackInput>,
        call: &TypedExpr,
        member: Option<usize>,
        call_subjects: &[TypedExpr],
    ) -> Option<CallbackProjection> {
        let ExprKind::Call(id, args) = &call.kind else {
            return None;
        };
        let function = self.lowered.get(id)?;
        let ExprKind::Case {
            subjects, clauses, ..
        } = &function.body.kind
        else {
            return None;
        };
        let [clause] = clauses.as_slice() else {
            return None;
        };
        if !clause.checks.is_empty() || !clause.guards.is_empty() {
            return None;
        }
        // Function instances can share a widened atom parameter. The
        // actual argument at this invocation still has its precise type.
        let argument = |value: &TypedExpr, shadowed: &BTreeSet<u32>| {
            let ExprKind::Variable(mut version) = value.kind else {
                return None;
            };
            if shadowed.contains(&version) {
                return None;
            }
            if let Some((_, binding)) = clause.bindings.iter().rev().find(|(v, _)| *v == version) {
                let ExprKind::CaseValue { subject, steps } = &binding.kind else {
                    return None;
                };
                if !steps.is_empty() {
                    return None;
                }
                let ExprKind::Variable(input) = subjects.get(*subject)?.kind else {
                    return None;
                };
                version = input;
            }
            let index = function.params.iter().position(|(v, _)| *v == version)?;
            args.get(index)
        };
        let mut tags = BTreeSet::new();
        let mut resolve = |body: &TypedExpr, shadowed: &BTreeSet<u32>| {
            // A fresh read in the body happens at invocation. Only inspect
            // a direct read here. A callee variable can share its version
            // number with an unrelated binding in the caller.
            let saved = fetch::saved(body);
            let (value, key) = match fetch::projection(body).or_else(|| lookup_operands(body)) {
                Some((map, key, default)) => {
                    let actual = argument(key, shadowed);
                    // apply/2 joins all argument types in the list layout.
                    // A literal list still identifies the selected position.
                    let ty = if let Some(ExprKind::CaseValue { subject: 1, steps }) =
                        actual.map(|v| &v.kind)
                        && let [MatchStep::ListItem { index, .. }] = steps.as_slice()
                        && let ExprKind::List { items, tail: None } = &call_subjects.get(1)?.kind
                    {
                        items.get(*index)?.ty
                    } else {
                        actual.unwrap_or(key).ty
                    };
                    // Resolve a widened default at the same call site
                    // as its key. A distinct binding can have the same
                    // layout but name an entirely different module.
                    let default = match default {
                        CallbackFallback::Value(formal)
                            if self.shapes.exact_atoms(formal.ty()).is_none() =>
                        {
                            let actual = super::written_map::lookup_default(body)
                                .and_then(|value| argument(value, shadowed));
                            actual.map_or(default, |value| {
                                CallbackFallback::Value(value.ty.canonical_key())
                            })
                        }
                        _ => default,
                    };
                    (map, Some((ty.canonical_key(), default)))
                }
                None => (saved.map_or(body, |(pair, _)| pair), None),
            };
            if let Some((key, default)) = key
                && matches!(value.kind, ExprKind::EnvRead { .. })
            {
                // Unlike an ordinary registry lookup this projection must
                // pass the final proof, just like a captured map below.
                let cell = self
                    .written_cell(value)
                    .or_else(|| self.startup_cell(value))?;
                return Some((cell, key, default));
            }
            let arg = argument(value, shadowed)?;
            let source = match &arg.kind {
                ExprKind::CaseValue { subject: 0, steps } => {
                    match (member, steps.as_slice(), input?) {
                        (None, [MatchStep::Field(index)], CallbackInput::Captures(fields)) => {
                            fields.get(index)?.clone()
                        }
                        (
                            Some(i),
                            [MatchStep::Variant(id), MatchStep::Field(index)],
                            CallbackInput::Variants(all),
                        ) if i == *id => all.get(i)?.get(index)?.clone(),
                        _ => return None,
                    }
                }
                _ => self.callback_value(arg)?,
            };
            let source = if let Some((_, default)) = saved {
                if let CallbackValue::Received(cell, key, tag) = source {
                    tags.insert(tag);
                    CallbackValue::Field(cell, key, default)
                } else {
                    source.payload(default)?
                }
            } else {
                source
            };
            let (cell, key, default) = match (source, key) {
                (CallbackValue::Map(cell), Some((key, default))) => (cell, key, default),
                (CallbackValue::Field(cell, key, default), None) => (cell, key, default),
                _ => return None,
            };
            if self.runtime_map(cell).is_none() {
                self.initial_map(cell)?;
            }
            Some((cell, key, default))
        };
        // A conditional can return fields from distinct settings. Do
        // not narrow a mixed result when even one branch is unknown.
        let mut fields = CallbackFields::new();
        let mut startup_only = BTreeSet::new();
        let mut literals = BTreeSet::new();
        let mut defaults = BTreeSet::new();
        let mut pending = vec![(&clause.body, BTreeSet::new())];
        while let Some((body, shadowed)) = pending.pop() {
            match &body.kind {
                ExprKind::Case {
                    clauses,
                    failure:
                        crate::analysis::MatchFailure::Case | crate::analysis::MatchFailure::SourceCase,
                    ..
                } if !clauses.is_empty()
                    && fetch::projection(body).is_none()
                    && fetch::saved(body).is_none() =>
                {
                    for branch in clauses {
                        let mut local = shadowed.clone();
                        local.extend(branch.bindings.iter().map(|(v, _)| *v));
                        pending.push((&branch.body, local));
                    }
                }
                ExprKind::Block(items) => pending.push((items.last()?, shadowed)),
                ExprKind::Atom(atom) => {
                    literals.insert(WrittenAtom {
                        map_default: None,
                        name: atom.clone(),
                        file: body.span.file.clone(),
                        line: body.span.line as usize,
                        column: body.span.column as usize,
                    });
                }
                _ => {
                    let (cell, keys, default) = resolve(body, &shadowed)?;
                    // The key may itself be captured or passed as an argument.
                    // Each possible field needs its own write and source proof.
                    let keys = self
                        .shapes
                        .exact_atoms(keys.ty())
                        .filter(|s| !s.is_empty())?;
                    for key in keys {
                        let choices = self
                            .callback_choices(cell, key, default, &mut defaults)
                            .or_else(|| {
                                // An update to a computed key can widen the map
                                // after a callback has already read it. Require
                                // the final ordering proof for this field.
                                if !matches!(default, CallbackFallback::Raise)
                                    || self.field_insertions(cell, key, true).is_none()
                                    || self.field_insertions(cell, key, false).is_some()
                                {
                                    return None;
                                }
                                let atoms = self.map_choices(cell, key)?;
                                startup_only.insert((cell, key.clone()));
                                Some(atoms)
                            })?;
                        fields
                            .entry((cell, vec![key.clone()]))
                            .or_default()
                            .extend(choices);
                    }
                }
            }
        }
        Some(CallbackProjection {
            fields,
            tags,
            startup_only,
            literals,
            defaults,
        })
    }
}
