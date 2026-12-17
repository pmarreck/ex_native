//! Specialize environment reads only on the arguments that select cells.
//! Two input variables can have identical choices and still vary independently.
//! Give each shared source the index of its first use in the callee. This
//! keeps the instance independent of the caller's lexical variable numbers.

use super::{Analyzer, ExprKind, TypedExpr};
use crate::wire::{Function, Implementation};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::analysis) struct ReadParameters {
    bindings: BTreeMap<u32, (usize, BTreeSet<String>)>,
}

impl ReadParameters {
    pub(in crate::analysis) fn is_empty(&self) -> bool {
        self.bindings.is_empty()
    }

    pub(in crate::analysis) fn remove(&mut self, target: u32) {
        self.bindings.remove(&target);
    }

    pub(in crate::analysis) fn bind(&mut self, target: u32, previous: &Self, source: u32) {
        if let Some(binding) = previous.bindings.get(&source).cloned() {
            self.bindings.insert(target, binding);
        }
    }
}

impl Analyzer<'_> {
    fn read_parameter(&self, version: u32) -> Option<&(usize, BTreeSet<String>)> {
        self.stack.last()?.read_parameters.bindings.get(&version)
    }

    pub(super) fn parameter_keys(&self, version: u32) -> Option<BTreeSet<String>> {
        Some(self.read_parameter(version)?.1.clone())
    }

    pub(super) fn shared_read_source(&self, a: u32, b: u32) -> bool {
        a == b
            || matches!((self.read_parameter(a), self.read_parameter(b)),
            (Some((left, _)), Some((right, _))) if left == right)
    }

    pub(in crate::analysis) fn read_parameters(
        &self,
        function: &Function,
        inputs: &[TypedExpr],
    ) -> ReadParameters {
        let mut parameters = ReadParameters::default();
        let mut groups = BTreeMap::new();
        for &index in &function.read_params {
            let Some(input) = inputs.get(index) else {
                continue;
            };
            let Some(keys) = self.read_key_choices(input) else {
                continue;
            };
            let version = match function.implementation.as_ref() {
                Some(Implementation::Direct { params, .. }) => match params.get(index) {
                    Some(&version) => version,
                    None => continue,
                },
                Some(Implementation::Clauses { captures, .. }) => captures
                    .get(index)
                    .copied()
                    .unwrap_or(u32::MAX - index as u32),
                None => continue,
            };
            let group = if let ExprKind::Variable(source) = input.kind {
                let identity = self.read_parameter(source).map(|p| p.0).ok_or(source);
                *groups.entry(identity).or_insert(index)
            } else {
                index
            };
            parameters.bindings.insert(version, (group, keys));
        }
        parameters
    }
}
