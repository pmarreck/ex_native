//! Retain correlations lost when a keyword list has one element type.
//! To specialize a lookup every possible list must supply the field.
//! A later write in the same program can precede the next recursive read.
use super::{
    Analyzer, ExprKind, ReceiverSource, TypedExpr, compiled_module, missing_module, unbounded,
};
use crate::analysis::{EnvKey, Target, Type};
use crate::diagnostic::Diagnostic;
use crate::wire::{KeywordAssignment, KeywordNames};
use std::collections::BTreeSet;

// A key is guaranteed only if every assignment supplies it. Join
// alternatives per key so different combinations do not require
// remembering every possible list.
pub(super) fn merge(current: &mut KeywordAssignment, mut incoming: KeywordAssignment) -> bool {
    let old_count = current.non_atoms.len();
    current.non_atoms.extend(incoming.non_atoms);
    let mut changed = current.non_atoms.len() != old_count;
    changed |= incoming.any_non_atom && !current.any_non_atom;
    current.any_non_atom |= incoming.any_non_atom;
    current.guaranteed.retain(|key, names| {
        let Some(extra) = incoming.guaranteed.remove(key) else {
            changed = true;
            return false;
        };
        changed |= names.include(extra);
        true
    });
    changed |= current.updates_same_map && !incoming.updates_same_map;
    current.updates_same_map &= incoming.updates_same_map;
    changed |= merge_names(&mut current.possible, incoming.possible);
    changed | merge_names(&mut current.map_insertions, incoming.map_insertions)
}

fn merge_names<K: Ord>(
    current: &mut Option<std::collections::BTreeMap<K, KeywordNames>>,
    incoming: Option<std::collections::BTreeMap<K, KeywordNames>>,
) -> bool {
    let mut changed = false;
    if let Some(known) = current {
        if let Some(fields) = incoming {
            for (key, value) in fields {
                if let Some(existing) = known.get_mut(&key) {
                    changed |= existing.include(value);
                } else {
                    known.insert(key, value);
                    changed = true;
                }
            }
        } else {
            *current = None;
            changed = true;
        }
    }
    changed
}

impl KeywordNames {
    pub(super) fn include(&mut self, extra: Self) -> bool {
        let before = self.atoms.len();
        self.atoms.extend(extra.atoms);
        let changed = before != self.atoms.len() || extra.unknown && !self.unknown;
        self.unknown |= extra.unknown;
        changed
    }
}

impl Analyzer<'_> {
    pub(super) fn remember_fields(&mut self, cell: usize, value: &TypedExpr) {
        if self.target != Target::Actor && self.initial_map(cell).is_none() {
            return;
        }
        let mut fields = self
            .map_write(cell, value)
            .or_else(|| self.keyword_fields(value))
            .unwrap_or_default();
        // Putting a different field back into the same setting preserves
        // the original key. Other assignments are joined below and can
        // invalidate the guarantee or add alternate names. Keep a loader
        // replacement and copies from other settings conservative.
        if let ExprKind::Call(id, args) = &value.kind
            && self.lowered.get(id).is_some_and(|f| f.native_keyword_put)
            && let [list, key, _] = args.as_slice()
            && let ExprKind::Atom(name) = &key.kind
            && self.direct_keyword_cell(list) == Some(cell)
            && let EnvKey::Application(app, setting) = &self.env.cells[cell].name
            && !self.env_lifecycle.contains(app)
            && !self.env.lifecycle.contains(app)
            && !self
                .project
                .runtime_writes
                .iter()
                .any(|write| matches!(write.path.as_slice(), [a,k,..] if a == app && k == setting))
            && let Some(initial) = self.env.cells[cell].initial.as_ref()
            && let Some(mut previous) = self.keyword_fields(initial)
        {
            previous.guaranteed.remove(name);
            previous.non_atoms.remove(name);
            fields.guaranteed.extend(previous.guaranteed);
            fields.non_atoms.extend(previous.non_atoms);
        }
        // A later insertion can affect a saved getter without
        // changing the storage layout. Recheck newly added keys.
        if fields.map_insertions.as_ref().is_some_and(|updates| {
            updates.keys().any(|key| {
                key.as_ref()
                    .is_none_or(|key| !fields.guaranteed.contains_key(key))
            })
        }) {
            self.env.cells[cell].keyword_read = true;
        }
        let assignments = &mut self.env.cells[cell].keyword_assignments;
        if let Some(current) = assignments {
            merge(current, fields);
        } else {
            *assignments = Some(fields);
        }
    }

    pub(in crate::analysis) fn keyword_fields(
        &self,
        value: &TypedExpr,
    ) -> Option<KeywordAssignment> {
        if self.target != Target::Actor {
            return None;
        }
        if let ExprKind::Variable(version) = value.kind {
            return self
                .stack
                .last()?
                .read_parameters
                .keyword_fields
                .get(&version)
                .cloned();
        }
        if let ExprKind::Call(id, args) = &value.kind
            && self.lowered.get(id).is_some_and(|f| f.native_keyword_put)
            && let [input, key, item] = args.as_slice()
            && let ExprKind::Atom(name) = &key.kind
        {
            // Keyword.put removes every older occurrence of the key.
            // An open input still guarantees this field after the put.
            let mut fields = self.keyword_fields(input).unwrap_or_default();
            fields.guaranteed.remove(name);
            fields.non_atoms.remove(name);
            if let Some(known) = &mut fields.possible {
                known.remove(name);
            }
            if item.ty.is_atom() {
                let atoms = self.shapes.exact_atoms(item.ty).cloned();
                let names = KeywordNames {
                    unknown: atoms.is_none(),
                    atoms: atoms.unwrap_or_default(),
                };
                if let Some(known) = &mut fields.possible {
                    known.insert(name.clone(), names.clone());
                }
                fields.guaranteed.insert(name.clone(), names);
            } else {
                fields.non_atoms.insert(name.clone());
            }
            return Some(fields);
        }
        let mut fields = KeywordAssignment::default();
        if let ExprKind::List { items, tail: None } = &value.kind {
            let mut seen = BTreeSet::new();
            let mut complete = true;
            for entry in items {
                let ExprKind::Tuple(pair) = &entry.kind else {
                    complete = false;
                    break;
                };
                let [key, item] = pair.as_slice() else {
                    complete = false;
                    break;
                };
                let ExprKind::Atom(name) = &key.kind else {
                    complete = false;
                    break;
                };
                // Keyword.get and fetch! stop on the first matching key.
                // An unknown earlier key may shadow any subsequent pair.
                // A non-atom is not an unknown module name. It invalidates
                // the guarantee, even if a later duplicate is an atom.
                if seen.insert(name) {
                    if !item.ty.is_atom() {
                        fields.non_atoms.insert(name.clone());
                        continue;
                    }
                    let atoms = self.shapes.exact_atoms(item.ty).cloned();
                    fields.guaranteed.insert(
                        name.clone(),
                        KeywordNames {
                            unknown: atoms.is_none(),
                            atoms: atoms.unwrap_or_default(),
                        },
                    );
                }
            }
            if complete {
                fields.possible = Some(fields.guaranteed.clone());
            }
            return (fields != KeywordAssignment::default()).then_some(fields);
        }
        None
    }

    pub(super) fn written_keyword(&self, expr: &TypedExpr) -> Option<(usize, String)> {
        if self.target != Target::Actor || self.in_loader() {
            return None;
        }
        let (list, key) = self.keyword_input(expr)?;
        let cell = self.written_field(list, Some(key))?;
        self.field_choices(cell, key)?;
        Some((cell, key.clone()))
    }

    pub(in crate::analysis) fn keyword_snapshot(
        &self,
        list: &TypedExpr,
    ) -> Option<(usize, BTreeSet<String>)> {
        if self.target != Target::Actor && !self.map_snapshot_type(list.ty) {
            return None;
        }
        if let ExprKind::Variable(version) = list.kind {
            return self
                .stack
                .last()?
                .read_parameters
                .keyword_snapshots
                .get(&version)
                .cloned();
        }
        if let ExprKind::Call(id, args) = &list.kind
            && self.lowered.get(id).is_some_and(|f| f.native_keyword_put)
            && let [input, key, _] = args.as_slice()
            && let ExprKind::Atom(name) = &key.kind
        {
            let (cell, mut replaced) = self.keyword_snapshot(input)?;
            replaced.insert(name.clone());
            return Some((cell, replaced));
        }
        let cell = self.direct_keyword_cell(list)?;
        (self.shapes.is_list_domain(list.ty)
            // A write can widen a literal map to a union of maps.
            // The read still identifies the same configuration cell.
            || self.map_snapshot_type(list.ty))
        .then_some((cell, BTreeSet::new()))
    }

    fn direct_keyword_cell(&self, list: &TypedExpr) -> Option<usize> {
        let ExprKind::EnvRead {
            cell,
            present,
            absent,
        } = &self.getter_read(list).kind
        else {
            return None;
        };
        if !matches!(present.kind, ExprKind::EnvValue)
            || absent
                .as_deref()
                .is_some_and(|fallback| !matches!(fallback.kind, ExprKind::Raise(..)))
        {
            return None;
        }
        Some(*cell)
    }

    pub(super) fn written_cell(&self, list: &TypedExpr) -> Option<usize> {
        self.written_field(list, None)
    }

    fn written_field(&self, list: &TypedExpr, key: Option<&str>) -> Option<usize> {
        let cell = if let Some(cell) = self.direct_keyword_cell(list) {
            cell
        } else {
            let (cell, replaced) = self.keyword_snapshot(list)?;
            if !replaced.is_empty() && key.is_none_or(|name| replaced.contains(name)) {
                return None;
            }
            cell
        };
        let entry = &self.env.cells[cell];
        let EnvKey::Application(app, setting) = &entry.name else {
            return None;
        };
        if self.env_lifecycle.contains(app) || self.env.lifecycle.contains(app) {
            return None;
        }
        let previous = self
            .project
            .mutable_settings
            .as_ref()?
            .get(&(app.clone(), setting.clone()));
        if !entry.written_by_application
            && previous.is_none()
            && !self.env_layouts.contains_key(&entry.name)
        {
            return None;
        }
        Some(cell)
    }

    // Keep bounded alternatives available even when a different write
    // is unbounded. Only the final receiver analysis may rule it out.
    pub(super) fn field_choices(&self, cell: usize, key: &str) -> Option<KeywordNames> {
        let entry = &self.env.cells[cell];
        let EnvKey::Application(app, setting) = &entry.name else {
            return None;
        };
        let mut names = if let Some(names) = self.map_choices(cell, key) {
            names
        } else if self
            .project
            .runtime_writes
            .iter()
            .any(|w| matches!(w.path.as_slice(),[a,k,..] if a==app && k==setting))
        {
            if !self.startup_supplies(cell, key) {
                return None;
            }
            let paths = self.boot_paths();
            let path = paths.append(super::paths::Path::default(), &[key.to_owned()])?;
            paths
                .atoms(cell, path)?
                .iter()
                .cloned()
                .collect::<BTreeSet<_>>()
        } else {
            let ExprKind::List { items, tail: None } = &entry.initial.as_ref()?.kind else {
                return None;
            };
            let mut found = None;
            for item in items {
                let ExprKind::Tuple(pair) = &item.kind else {
                    return None;
                };
                let [k, v] = pair.as_slice() else { return None };
                let ExprKind::Atom(k) = &k.kind else {
                    return None;
                };
                if k == key {
                    let ExprKind::Atom(atom) = &v.kind else {
                        return None;
                    };
                    found = Some(atom.clone());
                    break;
                }
            }
            BTreeSet::from([found?])
        };
        let previous = self
            .project
            .mutable_settings
            .as_ref()?
            .get(&(app.clone(), setting.clone()));
        let mut unknown = names.is_empty();
        for fields in entry.keyword_assignments.iter().chain(previous) {
            let values = fields.guaranteed.get(key)?;
            names.extend(values.atoms.iter().cloned());
            unknown |= values.unknown;
        }
        Some(KeywordNames {
            atoms: names,
            unknown,
        })
    }

    pub(super) fn written_keyword_type(&mut self, cell: usize, key: &str) -> Option<Type> {
        let names = self.field_choices(cell, key)?;
        self.env.cells[cell].keyword_read = true;
        if names.unknown {
            return Some(Type::ATOM);
        }
        let choices = names
            .atoms
            .iter()
            .map(|name| self.shapes.atom(name))
            .collect::<Vec<_>>();
        Some(self.shapes.union(choices))
    }

    pub(in crate::analysis) fn configured_server_modules(
        &mut self,
        expr: &TypedExpr,
        mut providers: Option<BTreeSet<String>>,
        failure: &'static str,
    ) -> Result<Option<BTreeSet<String>>, Diagnostic> {
        let mut cells = BTreeSet::new();
        self.module_cells(expr, &mut cells);
        for (cell, origin) in cells {
            // A later application write can invalidate a startup projection
            // on the next pass, including when the list layout is mixed.
            if let ReceiverSource::MapCandidates(key, branches) = origin {
                if providers.is_none() {
                    providers =
                        Some(self.check_inserted_branches(cell, key, branches, expr, failure)?);
                }
                continue;
            }
            if let ReceiverSource::LookupDefault(site) = origin {
                // On the first pass later assignments may be unknown.
                // Recheck whether they all supply the requested key.
                self.env.cells[cell].keyword_read = true;
                if providers
                    .as_ref()
                    .is_some_and(|names| names.contains(&site.name))
                {
                    self.env.cells[cell].written_receivers.insert(site);
                }
                continue;
            }
            if let ReceiverSource::Fixed { atom, direct, .. } = origin {
                // The first read may precede discovery of a recursive
                // write even if there is no runtime loader. Revisit it
                // after collecting every reached application assignment.
                self.env.cells[cell].keyword_read = true;
                if direct && providers.is_none() {
                    providers = Some(BTreeSet::from([atom]));
                }
                continue;
            }
            if let ReceiverSource::Startup { key, direct } = origin {
                self.env.cells[cell].keyword_read = true;
                // A mixed list retains its full element layout. Only a
                // direct projection is guaranteed to use this field.
                if direct && providers.is_none() {
                    let paths = self.boot_paths();
                    providers = paths
                        .append(super::paths::Path::default(), &[key])
                        .and_then(|path| paths.atoms(cell, path))
                        .filter(|names| !names.is_empty())
                        .map(|names| names.iter().cloned().collect());
                }
                continue;
            }
            if let ReceiverSource::Computed { keys, direct } = origin {
                self.env.cells[cell].keyword_read = true;
                providers =
                    self.computed_server_modules(cell, keys, expr, providers, direct, failure)?;
                continue;
            }
            let ReceiverSource::Written { key, direct } = origin else {
                continue;
            };
            self.env.cells[cell].keyword_read = true;
            let Some(choices) = self.field_choices(cell, &key) else {
                continue;
            };
            let EnvKey::Application(app, setting) = &self.env.cells[cell].name else {
                continue;
            };
            let keys = [key];
            let compiled = |name: &String| {
                name == "erlang"
                    || compiled_module(self.project, name, self.definitions.values().copied())
            };
            // An earlier snapshot may still have its own finite set.
            if providers
                .as_ref()
                .is_some_and(|names| names.iter().all(compiled))
            {
                continue;
            }
            // A direct projection can use the known branches provisionally.
            // Never narrow ordinary data. The final pass must prove that
            // no other receiver can reach the dispatch before emission.
            // An unrelated field (e.g. retries: 3) can widen the list's
            // element type beyond atoms. Dispatch still tests the stored
            // value and the final pass verifies the selected key at this site.
            if direct
                && providers
                    .as_ref()
                    .is_none_or(|names| names.is_subset(&choices.atoms))
            {
                let mut branches = providers.clone().unwrap_or_else(|| choices.atoms.clone());
                branches.retain(compiled);
                if !branches.is_empty() {
                    let owner = self
                        .stack
                        .last()
                        .expect("server dispatch inside a function");
                    self.env.cells[cell].deferred_server_modules.insert(
                        (owner.instance.clone(), expr.id.clone(), keys.to_vec()),
                        crate::analysis::app_env::DeferredServerModule {
                            span: expr.span.clone(),
                            branches: branches.clone(),
                            failure,
                            invalid_exports: Default::default(),
                            verified: false,
                        },
                    );
                    providers = Some(branches);
                    continue;
                }
            }
            let message = if let Some(missing) = choices.atoms.iter().find(|name| !compiled(name))
                && !choices.unknown
            {
                missing_module(app, setting, &keys, missing)
            } else {
                unbounded(app, setting, &keys, "An application write")
            };
            return Err(self.reject("EXN-CONFIG-MODULE", message, &expr.span));
        }
        Ok(providers)
    }
}

impl Analyzer<'_> {
    // Use the selected field only at the dispatch site. The expression
    // itself still evaluates with the shared helper's full return layout.
    pub(in crate::analysis) fn local_keyword_modules(
        &self,
        value: &TypedExpr,
    ) -> Option<BTreeSet<String>> {
        if self.target != Target::Actor {
            return None;
        }
        if let ExprKind::Variable(version) = value.kind {
            return self
                .stack
                .last()?
                .read_parameters
                .local_modules
                .get(&version)
                .cloned();
        }
        if let ExprKind::MapGetRequired { map, .. } = &value.kind
            && matches!(map.kind, ExprKind::MapPut { .. })
        {
            return self.shapes.exact_atoms(value.ty).cloned();
        }
        if let Some(names) = self.optional_map_modules(value) {
            return Some(names);
        }
        let (list, key) = self.keyword_operands(value)?;
        let keys = self
            .read_key_choices(key)
            .or_else(|| self.shapes.exact_atoms(key.ty).cloned())?;
        let fields = self.keyword_fields(list)?;
        // Each possible key must select a known atom. In particular a
        // numeric sibling can never be dropped from a computed choice.
        let mut modules = BTreeSet::new();
        for name in keys {
            let choices = fields.guaranteed.get(&name)?;
            if choices.unknown || choices.atoms.is_empty() {
                return None;
            }
            modules.extend(choices.atoms.iter().cloned());
        }
        (!modules.is_empty()).then_some(modules)
    }
}
