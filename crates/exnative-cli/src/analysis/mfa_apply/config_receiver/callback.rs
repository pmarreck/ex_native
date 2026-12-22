//! Resolve the return of a local closure before dispatch needs its
//! callback definitions. Every return must be a captured atom or a
//! required projection from a known map. Final receiver analysis checks the
//! actual reaching values against these provisional branches.
use super::{Analyzer, ExprKind, TypedExpr};
use crate::analysis::{
    MatchStep, Target,
    app_env::{CallbackInput, CallbackValue, WrittenAtom},
};
use crate::shapes::Shape;
use std::collections::{BTreeMap, BTreeSet};

pub(super) type CallbackFields = BTreeMap<(usize, Vec<String>), BTreeSet<String>>;

impl Analyzer<'_> {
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
        let (map, key) = match &expr.kind {
            ExprKind::MapGetRequired { map, key, .. } => {
                (map.as_ref(), Some(self.literal_module(key)?))
            }
            _ => (expr, None),
        };
        let (cell, replaced) = self.keyword_snapshot(map)?;
        if !replaced.is_empty() || !self.map_snapshot_type(map.ty) {
            return None;
        }
        Some(match key {
            Some(key) => CallbackValue::Field(cell, key),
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
    ) -> Option<(CallbackFields, BTreeSet<WrittenAtom>)> {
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
            let mut fields = CallbackFields::new();
            let mut literals = BTreeSet::new();
            for clause in clauses {
                if matches!(clause.body.kind, ExprKind::BadArity { .. }) {
                    continue;
                }
                let member = super::variants::invocation_member(&self.shapes, callee, clause)?;
                let (projected, sites) = self.project_call(input.as_ref(), &clause.body, member)?;
                for (path, choices) in projected {
                    fields.entry(path).or_default().extend(choices);
                }
                literals.extend(sites);
            }
            return (!fields.is_empty() || !literals.is_empty()).then_some((fields, literals));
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
        self.project_call(self.callback_input(callee).as_ref(), call, None)
    }

    fn project_call(
        &self,
        input: Option<&CallbackInput>,
        call: &TypedExpr,
        member: Option<usize>,
    ) -> Option<(CallbackFields, BTreeSet<WrittenAtom>)> {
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
        let resolve = |body: &TypedExpr, shadowed: &BTreeSet<u32>| {
            // A fresh read in the body happens at invocation. Only inspect
            // a direct read here. A callee variable can share its version
            // number with an unrelated binding in the caller.
            if let ExprKind::MapGetRequired { map, key, .. } = &body.kind
                && matches!(map.kind, ExprKind::EnvRead { .. })
                && matches!(key.kind, ExprKind::Atom(_))
            {
                return self.registry_field(body);
            }
            let (value, key) = match &body.kind {
                ExprKind::MapGetRequired { map, key, .. } => {
                    let ExprKind::Atom(key) = &key.kind else {
                        return None;
                    };
                    (map.as_ref(), Some(key))
                }
                _ => (body, None),
            };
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
            let arg = args.get(index)?;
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
            let (cell, key) = match (source, key) {
                (CallbackValue::Map(cell), Some(key)) => (cell, key.clone()),
                (CallbackValue::Field(cell, key), None) => (cell, key),
                _ => return None,
            };
            self.map_choices(cell, &key)?;
            let choices = self.field_choices(cell, &key)?;
            // Keep the known candidates provisionally. A projected callback
            // always records a site-specific proof. The final pass rejects
            // an unbounded write if it actually reaches this read.
            Some((cell, key, choices.atoms))
        };
        // A conditional can return fields from distinct settings. Do
        // not narrow a mixed result when even one branch is unknown.
        let mut fields = CallbackFields::new();
        let mut literals = BTreeSet::new();
        let mut pending = vec![(&clause.body, BTreeSet::new())];
        while let Some((body, shadowed)) = pending.pop() {
            match &body.kind {
                ExprKind::Case {
                    clauses,
                    failure:
                        crate::analysis::MatchFailure::Case | crate::analysis::MatchFailure::SourceCase,
                    ..
                } if !clauses.is_empty() => {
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
                    let (cell, key, choices) = resolve(body, &shadowed)?;
                    fields.entry((cell, vec![key])).or_default().extend(choices);
                }
            }
        }
        Some((fields, literals))
    }
}
