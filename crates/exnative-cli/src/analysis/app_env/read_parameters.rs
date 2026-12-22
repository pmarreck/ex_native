//! Specialize environment reads only on the arguments that select cells.
//! Two input variables can have identical choices and still vary independently.
//! Give each shared source the index of its first use in the callee. This
//! keeps the instance independent of the caller's lexical variable numbers.

use super::{Analyzer, ExprKind, TypedExpr};
use crate::wire::{Function, Implementation};
use std::collections::{BTreeMap, BTreeSet};

/// A tail of a configured list keeps the cell and advances its first row.
/// Both participate in specialization, even for homogeneous tuple layouts.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::analysis) struct PairSource {
    pub(in crate::analysis) cell: usize,
    pub(in crate::analysis) offset: usize,
    pub(in crate::analysis) end: usize,
}
pub(in crate::analysis) type PairSources = BTreeMap<Option<String>, PairSource>;

// Preserve a saved Map.put until the store is known. Its complete
// storage layout alone cannot tell which field the key can replace.
#[cfg(feature = "independent")]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::analysis) struct MapUpdate {
    pub(in crate::analysis) cell: usize,
    pub(in crate::analysis) key: crate::shapes::TypeKey,
    pub(in crate::analysis) value: crate::shapes::TypeKey,
}

#[cfg(feature = "independent")]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::analysis) enum CallbackFallback {
    Raise,
    Nil,
    AtomGuard(crate::shapes::TypeKey),
    Value(crate::shapes::TypeKey),
}

// Local callback inputs must stay attached to a binding. The closure
// type describes the layout and cannot identify the configured setting.
#[cfg(feature = "independent")]
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::analysis) enum CallbackValue {
    Map(usize),
    Field(usize, crate::shapes::TypeKey, CallbackFallback),
    Fetched(usize, crate::shapes::TypeKey),
    Received(usize, crate::shapes::TypeKey, String),
}
#[cfg(feature = "independent")]
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::analysis) enum CallbackInput {
    Value(CallbackValue),
    Captures(BTreeMap<usize, CallbackValue>),
    Variants(Vec<BTreeMap<usize, CallbackValue>>),
}

#[derive(Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::analysis) struct ReadParameters {
    #[cfg(feature = "independent")]
    pub(in crate::analysis) callback_inputs: BTreeMap<u32, CallbackInput>,
    // Preserve the source setting across helpers that must select a
    // directory before whole-program configuration validation can run.
    pub(in crate::analysis) receiver_cells: BTreeMap<u32, super::ReceiverOrigins>,
    /// Configured pair projections participate in the instance key. Equal
    /// atom layouts may select different callbacks in two calls to a helper.
    pub(in crate::analysis) pair_fields: BTreeMap<u32, (usize, usize, usize)>,
    pub(in crate::analysis) pair_sources: BTreeMap<u32, PairSources>,
    // The layout of a heterogeneous list loses which key selected
    // an atom. Retain only facts about whole, immutable lists.
    #[cfg(feature = "independent")]
    pub(in crate::analysis) keyword_fields: BTreeMap<u32, crate::wire::KeywordAssignment>,
    #[cfg(feature = "independent")]
    pub(in crate::analysis) map_updates: BTreeMap<u32, MapUpdate>,
    /// A list can outlive a write to its cell. A local Keyword.put
    /// preserves the snapshot for fields outside the replaced keys.
    #[cfg(feature = "independent")]
    pub(in crate::analysis) keyword_snapshots: BTreeMap<u32, (usize, BTreeSet<String>)>,
    // A key selected from an immutable local list may have a much
    // narrower set of atoms than the list's element layout.
    #[cfg(feature = "independent")]
    pub(in crate::analysis) local_modules: BTreeMap<u32, BTreeSet<String>>,
    bindings: BTreeMap<u32, (usize, BTreeSet<String>)>,
}

impl ReadParameters {
    pub(in crate::analysis) fn is_empty(&self) -> bool {
        #[cfg(feature = "independent")]
        if !self.callback_inputs.is_empty()
            || !self.keyword_fields.is_empty()
            || !self.keyword_snapshots.is_empty()
            || !self.map_updates.is_empty()
            || !self.local_modules.is_empty()
        {
            return false;
        }
        self.receiver_cells.is_empty()
            && self.bindings.is_empty()
            && self.pair_fields.is_empty()
            && self.pair_sources.is_empty()
    }

    pub(in crate::analysis) fn remove(&mut self, target: u32) {
        #[cfg(feature = "independent")]
        self.callback_inputs.remove(&target);
        #[cfg(feature = "independent")]
        self.keyword_fields.remove(&target);
        #[cfg(feature = "independent")]
        self.keyword_snapshots.remove(&target);
        #[cfg(feature = "independent")]
        self.map_updates.remove(&target);
        #[cfg(feature = "independent")]
        self.local_modules.remove(&target);
        self.bindings.remove(&target);
        self.receiver_cells.remove(&target);
        self.pair_fields.remove(&target);
        self.pair_sources.remove(&target);
    }

    pub(in crate::analysis) fn bind(&mut self, target: u32, previous: &Self, source: u32) {
        #[cfg(feature = "independent")]
        if let Some(input) = previous.callback_inputs.get(&source) {
            self.callback_inputs.insert(target, input.clone());
        }
        #[cfg(feature = "independent")]
        if let Some(fields) = previous.keyword_fields.get(&source) {
            self.keyword_fields.insert(target, fields.clone());
        }
        #[cfg(feature = "independent")]
        if let Some(&update) = previous.map_updates.get(&source) {
            self.map_updates.insert(target, update);
        }
        #[cfg(feature = "independent")]
        if let Some(cell) = previous.keyword_snapshots.get(&source) {
            self.keyword_snapshots.insert(target, cell.clone());
        }
        #[cfg(feature = "independent")]
        if let Some(names) = previous.local_modules.get(&source) {
            self.local_modules.insert(target, names.clone());
        }
        if let Some(cells) = previous.receiver_cells.get(&source) {
            self.receiver_cells.insert(target, cells.clone());
        }
        if let Some(sources) = previous.pair_sources.get(&source) {
            self.pair_sources.insert(target, sources.clone());
        }
        if let Some(field) = previous.pair_fields.get(&source) {
            self.pair_fields.insert(target, *field);
        }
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
        #[cfg(feature = "independent")]
        let writes = !function.write_params.is_empty() || !function.module_params.is_empty();
        #[cfg(not(feature = "independent"))]
        let writes = false;
        if !writes && function.read_params.is_empty() && self.env.cells.is_empty() {
            return parameters;
        }
        for (index, input) in inputs.iter().enumerate() {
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
            // Avoid specializing unrelated list consumers. A helper
            // storing two lists with equal layouts can receive different
            // callbacks, even if the set of atom values is identical.
            #[cfg(feature = "independent")]
            if function.write_params.contains(&index)
                && let Some(fields) = self.keyword_fields(input)
            {
                parameters.keyword_fields.insert(version, fields);
            }
            #[cfg(feature = "independent")]
            if function.write_params.contains(&index)
                && let Some(update) = self.map_update(input)
            {
                parameters.map_updates.insert(version, update);
            }
            #[cfg(feature = "independent")]
            if function.module_params.contains(&index)
                && let Some(names) = self.local_keyword_modules(input)
            {
                parameters.local_modules.insert(version, names);
            }
            if !self.env.cells.is_empty() {
                if function.registration_params.contains(&index)
                    || function.module_params.contains(&index)
                {
                    let mut cells = BTreeSet::new();
                    self.module_cells(input, &mut cells);
                    if !cells.is_empty() {
                        parameters.receiver_cells.insert(version, cells);
                    }
                }
                // A read before a write can be used after the write by
                // a different function. Carry its cell into specialization.
                // The final pass distinguishes individual read sites.
                #[cfg(feature = "independent")]
                if let Some(cell) = self.keyword_snapshot(input) {
                    parameters.keyword_snapshots.insert(version, cell);
                }
                let cells = self.pair_sources(input);
                if !cells.is_empty() {
                    parameters.pair_sources.insert(version, cells);
                }
                // A configured pair can supply both parts of an MFA. Keep
                // the selector available to callback_function without
                // counting it as a module in receiver_cells.
                if let ExprKind::Variable(source) = input.kind
                    && let Some(frame) = self.stack.last()
                    && let Some(field) = frame.read_parameters.pair_fields.get(&source)
                    && function.specializes_atom(index)
                {
                    parameters.pair_fields.insert(version, *field);
                }
            }
            if !function.read_params.contains(&index) {
                continue;
            }
            let Some(keys) = self.read_key_choices(input) else {
                continue;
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
