//! Track the values of existing atom fields through writes of Map.put
//! back to the same setting. A dynamic key may introduce new fields,
//! so this is deliberately not a complete layout of the resulting map.
use super::{Analyzer, ExprKind, TypedExpr};
use crate::analysis::{EnvKey, app_env::MapUpdate};
use crate::shapes::Shape;
use crate::wire::{KeywordAssignment, KeywordNames};
use std::collections::BTreeSet;

impl Analyzer<'_> {
    pub(super) fn map_snapshot_type(&self, ty: crate::analysis::Type) -> bool {
        self.shapes
            .alternatives(&ty)
            .iter()
            .all(|&member| matches!(self.shapes.get(member), Some(Shape::Map(..))))
    }

    pub(super) fn initial_map(
        &self,
        cell: usize,
    ) -> Option<&std::collections::BTreeMap<String, crate::analysis::Type>> {
        let entry = &self.env.cells[cell];
        let EnvKey::Application(app, setting) = &entry.name else {
            return None;
        };
        if self.env_lifecycle.contains(app)
            || self.env.lifecycle.contains(app)
            || self
                .project
                .runtime_writes
                .iter()
                .any(|w| matches!(w.path.as_slice(),[a,k,..] if a==app && k==setting))
        {
            return None;
        }
        let Shape::Map(_, Some(fields)) = self.shapes.get(entry.initial.as_ref()?.ty)? else {
            return None;
        };
        Some(fields)
    }

    pub(super) fn map_choices(&self, cell: usize, key: &str) -> Option<BTreeSet<String>> {
        self.shapes
            .exact_atoms(*self.initial_map(cell)?.get(key)?)
            .cloned()
    }

    pub(in crate::analysis) fn map_update(&self, value: &TypedExpr) -> Option<MapUpdate> {
        if let ExprKind::Variable(version) = value.kind {
            return self
                .stack
                .last()?
                .read_parameters
                .map_updates
                .get(&version)
                .copied();
        }
        let ExprKind::MapPut {
            map, key, value, ..
        } = &value.kind
        else {
            return None;
        };
        let (source, replaced) = self.keyword_snapshot(map)?;
        replaced.is_empty().then_some(MapUpdate {
            cell: source,
            key: key.ty.canonical_key(),
            value: value.ty.canonical_key(),
        })
    }

    pub(super) fn map_write(&self, cell: usize, value: &TypedExpr) -> Option<KeywordAssignment> {
        if let ExprKind::Map(entries) = &value.kind {
            self.initial_map(cell)?;
            return self.literal_map_write(entries);
        }
        let update = self.map_update(value)?;
        if cell != update.cell {
            return None;
        }
        let mut facts = KeywordAssignment {
            updates_same_map: true,
            ..Default::default()
        };
        let keys = self.shapes.exact_atoms(update.key.ty());
        let value = update.value.ty();
        let initial = self.initial_map(cell)?;
        if update.key.ty().is_atom() && value.is_atom() {
            let atoms = self.shapes.exact_atoms(value);
            let names = KeywordNames {
                unknown: atoms.is_none(),
                atoms: atoms.cloned().unwrap_or_default(),
            };
            let inserted = match keys {
                Some(keys) => keys
                    .iter()
                    .map(|key| (Some(key.clone()), names.clone()))
                    .collect(),
                None => std::collections::BTreeMap::from([(None, names)]),
            };
            facts.map_insertions = Some(inserted);
        } else if update.key.ty().is_atom() && (value.is_integer() || value.is_float()) {
            // Numeric writes add no module candidates. An ordinary
            // lookup must still account for every key they can select.
            facts.map_insertions = Some(Default::default());
            if let Some(keys) = keys {
                facts.non_atoms.extend(keys.iter().cloned());
            } else {
                facts.any_non_atom = true;
            }
        }
        for (name, ty) in initial {
            let Some(atoms) = self.shapes.exact_atoms(*ty) else {
                continue;
            };
            let mut names = KeywordNames {
                unknown: false,
                atoms: atoms.clone(),
            };
            if keys.is_none_or(|keys| keys.contains(name)) {
                if !value.is_atom() {
                    continue;
                }
                if let Some(extra) = self.shapes.exact_atoms(value) {
                    names.atoms.extend(extra.iter().cloned());
                } else {
                    names.unknown = true;
                }
            }
            facts.guaranteed.insert(name.clone(), names);
        }
        Some(facts)
    }
}

use super::ReceiverSource;
struct Lookup<'a> {
    map: &'a TypedExpr,
    key: &'a TypedExpr,
    default: Option<&'a TypedExpr>,
}

impl<'a> Lookup<'a> {
    fn read(expr: &'a TypedExpr) -> Option<Self> {
        match &expr.kind {
            ExprKind::MapGet {
                map, key, default, ..
            } => Some(Self {
                map,
                key,
                default: default.as_deref(),
            }),
            ExprKind::MapGetRequired { map, key, .. } => Some(Self {
                map,
                key,
                default: None,
            }),
            // :maps.get/3 binds all three arguments before swapping key
            // and map. Follow only a direct projection of each subject.
            ExprKind::Case {
                subjects, clauses, ..
            } => {
                let [clause] = clauses.as_slice() else {
                    return None;
                };
                if !clause.checks.is_empty()
                    || !clause.guards.is_empty()
                    || !clause.bindings.is_empty()
                {
                    return None;
                }
                let ExprKind::MapGet {
                    map,
                    key,
                    default: Some(value),
                    ..
                } = &clause.body.kind
                else {
                    return None;
                };
                let input = |arg: &TypedExpr| match &arg.kind {
                    ExprKind::CaseValue { subject, steps } if steps.is_empty() => {
                        subjects.get(*subject)
                    }
                    _ => None,
                };
                Some(Self {
                    map: input(map)?,
                    key: input(key)?,
                    default: Some(input(value)?),
                })
            }
            _ => None,
        }
    }
}

// The caller may ignore the fallback only after proving the key is
// present at startup and in every write. This inspects the lookup only.
// Its operands still execute in the original order, including the default.
pub(super) fn lookup_operands(
    expr: &TypedExpr,
) -> Option<(
    &TypedExpr,
    &TypedExpr,
    crate::analysis::app_env::CallbackFallback,
)> {
    use crate::analysis::app_env::CallbackFallback;
    let read = Lookup::read(expr)?;
    let fallback = match read.default {
        Some(value) => CallbackFallback::Value(value.ty.canonical_key()),
        None if matches!(expr.kind, ExprKind::MapGetRequired { .. }) => CallbackFallback::Raise,
        None => CallbackFallback::Nil,
    };
    Some((read.map, read.key, fallback))
}

impl Analyzer<'_> {
    pub(super) fn map_origin(&self, expr: &TypedExpr) -> Option<(usize, ReceiverSource)> {
        let Lookup { map, key, default } = Lookup::read(expr)?;
        let selected = self.shapes.exact_atoms(key.ty);
        let Some(cell) = self.written_cell(map) else {
            let (cell, replaced) = self.keyword_snapshot(map)?;
            let fields = self.initial_map(cell)?;
            let Some(keys) = selected else {
                // Any runtime atom may be absent. The fallback is a
                // separate source occurrence even if its name is also
                // present in a configured field.
                if key.ty.is_atom() && replaced.is_empty() {
                    return Self::default_origin(cell, default?);
                }
                return None;
            };
            // A callback can need its definition before final reachability
            // verification. Keep the selected configuration path available
            // for a missing export target on an immutable map.
            if replaced.is_empty()
                && keys.len() == 1
                && let Some(key) = keys.first()
                && let Some(ty) = fields.get(key)
                && let Some(atom) = self.shapes.singleton_atom(*ty)
                && self.shapes.singleton_atom(expr.ty) == Some(atom)
            {
                return Some((
                    cell,
                    ReceiverSource::Fixed {
                        key: key.clone(),
                        atom: atom.to_owned(),
                        direct: true,
                    },
                ));
            }
            if replaced.is_empty()
                && keys.len() > 1
                && keys.iter().all(|key| self.map_choices(cell, key).is_some())
            {
                return Some((
                    cell,
                    ReceiverSource::Computed {
                        keys: keys.clone(),
                        direct: true,
                    },
                ));
            }
            let value = default?;
            // Evaluate the default eagerly. Its value only contributes a
            // module when the immutable map can lack a selected key.
            if !replaced.is_empty() || keys.iter().all(|name| fields.contains_key(name)) {
                return None;
            }
            return Self::default_origin(cell, value);
        };
        // Only take this route when every key starts present. The
        // assignment join subsequently checks every reached write.
        // Even a finite result needs its field paths when dispatch
        // resolves exports before the final receiver verification.
        let exact = self.shapes.exact_atoms(expr.ty).is_some();
        let Some(keys) = selected.filter(|s| {
            !s.is_empty() && s.iter().all(|name| self.map_choices(cell, name).is_some())
        }) else {
            if exact {
                return None;
            }
            if let Some(keys) = selected
                && keys.len() == 1
                && let Some(key) = keys.first()
                && !self.initial_map(cell)?.contains_key(key)
                && let Some(branches) = self.new_field_branches(cell, key, default, expr)
            {
                return Some((
                    cell,
                    ReceiverSource::MapCandidates(key.clone(), Some(branches)),
                ));
            }
            let name = self.unbounded_map_key(cell, selected)?;
            return Some((cell, ReceiverSource::MapCandidates(name, None)));
        };
        // A single key already has a separate export check in
        // registry_field. Preserve the original finite type if any key
        // can disappear. It can include the caller's fallback, which
        // is not a configured value of that field.
        if exact
            && (keys.len() == 1
                || keys
                    .iter()
                    .any(|key| self.field_choices(cell, key).is_none()))
        {
            return None;
        }
        let source = if let Some(name) = self.literal_module(key) {
            ReceiverSource::Written {
                key: name,
                direct: true,
            }
        } else {
            ReceiverSource::Computed {
                keys: keys.clone(),
                direct: true,
            }
        };
        Some((cell, source))
    }
}

impl Analyzer<'_> {
    // A whole-map store can remove a key. Account for the caller's
    // default independently of the map's heterogeneous storage.
    pub(super) fn optional_map_modules(&self, expr: &TypedExpr) -> Option<BTreeSet<String>> {
        let Lookup { map, key, default } = Lookup::read(expr)?;
        let (cell, replaced) = self.keyword_snapshot(map)?;
        if !replaced.is_empty() {
            return None;
        }
        let fields = self.initial_map(cell)?;
        let keys = self.shapes.exact_atoms(key.ty)?;
        let mut names = match default {
            Some(value) => self.shapes.exact_atoms(value.ty)?.clone(),
            // A required read of an absent key raises before dispatch.
            None if matches!(expr.kind, ExprKind::MapGetRequired { .. }) => BTreeSet::new(),
            None => return None,
        };
        let mut missing = keys.iter().any(|key| !fields.contains_key(key));
        let mut collect = |member| {
            match self.shapes.get(member)? {
                Shape::Map(None, _) => missing = true,
                Shape::Map(_, Some(fields)) => {
                    for key in keys {
                        if let Some(ty) = fields.get(key) {
                            names.extend(self.shapes.exact_atoms(*ty)?.iter().cloned());
                        } else {
                            missing = true;
                        }
                    }
                }
                Shape::Map(_, None) => {
                    for name in keys {
                        let choices = self.inserted_map_values(cell, name)?;
                        if choices.unknown {
                            return None;
                        }
                        names.extend(choices.atoms);
                        if let Some(ty) = fields.get(name) {
                            names.extend(self.shapes.exact_atoms(*ty)?.iter().cloned());
                        } else {
                            missing = true;
                        }
                    }
                }
                _ => return None,
            }
            Some(())
        };
        for &member in self.shapes.alternatives(&map.ty) {
            collect(member)?;
        }
        // Before the environment layout stabilizes, a required read
        // can still see only the initial map. Include the writes seen
        // so far. The next pass rechecks the full storage layout.
        if default.is_none() {
            for (key, layout) in &self.env.cells[cell].application_writes {
                if key.is_none() {
                    for &member in self.shapes.alternatives(&layout.ty()) {
                        collect(member)?;
                    }
                }
            }
        }
        (missing && !names.is_empty()).then_some(names)
    }
}

impl Analyzer<'_> {
    // A field introduced by a store need not exist at startup. Use the
    // written key and value before map storage merges sibling layouts.
    fn unbounded_map_key(
        &self,
        cell: usize,
        selected: Option<&BTreeSet<String>>,
    ) -> Option<String> {
        self.initial_map(cell)?;
        if let Some(key) = selected.and_then(|keys| {
            keys.iter().find(|key| {
                self.inserted_map_values(cell, key)
                    .is_some_and(|choices| choices.unknown)
            })
        }) {
            return Some(key.clone());
        }
        let unrestricted =
            |ty: crate::analysis::Type| ty.is_atom() && self.shapes.exact_atoms(ty).is_none();
        for (key, layout) in &self.env.cells[cell].application_writes {
            if let Some(key) = key {
                if !unrestricted(layout.ty()) || !key.ty().is_atom() {
                    continue;
                }
                let inserted = self.shapes.exact_atoms(key.ty());
                if let Some(name) = selected.or(inserted).and_then(|names| {
                    names
                        .iter()
                        .find(|n| inserted.is_none_or(|keys| keys.contains(*n)))
                }) {
                    return Some(name.clone());
                }
            } else {
                for &member in self.shapes.alternatives(&layout.ty()) {
                    if let Some(Shape::Map(_, Some(fields))) = self.shapes.get(member)
                        && let Some((name, _)) = fields.iter().find(|(n, ty)| {
                            selected.is_none_or(|keys| keys.contains(*n)) && unrestricted(**ty)
                        })
                    {
                        return Some(name.clone());
                    }
                }
            }
        }
        None
    }
}

impl Analyzer<'_> {
    // An unrestricted key may insert any requested field. Preserve the
    // distinction between a known empty history and an opaque write.
    fn inserted_map_values(&self, cell: usize, key: &str) -> Option<KeywordNames> {
        let (recorded, names) = self.insertion_history(cell, key)?;
        recorded.then_some(names)
    }

    pub(super) fn insertion_history(&self, cell: usize, key: &str) -> Option<(bool, KeywordNames)> {
        self.field_insertions(cell, key, false)
    }

    pub(super) fn field_insertions(
        &self,
        cell: usize,
        key: &str,
        atom_guard: bool,
    ) -> Option<(bool, KeywordNames)> {
        let entry = &self.env.cells[cell];
        let EnvKey::Application(app, setting) = &entry.name else {
            return None;
        };
        let previous = self
            .project
            .mutable_settings
            .as_ref()?
            .get(&(app.clone(), setting.clone()));
        let mut writes = entry.keyword_assignments.iter().chain(previous).peekable();
        let recorded = writes.peek().is_some();
        let mut result = KeywordNames {
            unknown: false,
            atoms: BTreeSet::new(),
        };
        let selected = Some(key.to_owned());
        for write in writes {
            if !atom_guard && (write.any_non_atom || write.non_atoms.contains(key)) {
                return None;
            }
            let fields = write.map_insertions.as_ref()?;
            for value in fields.get(&None).into_iter().chain(fields.get(&selected)) {
                result.include(value.clone());
            }
        }
        Some((recorded, result))
    }
}

impl Analyzer<'_> {
    // An unbounded write can be too late, or already replaced.
    // The fallback belongs to the caller, never the setting. Do not
    // diagnose an unknown fallback as an application assignment.
    fn new_field_branches(
        &self,
        cell: usize,
        key: &str,
        default: Option<&TypedExpr>,
        expr: &TypedExpr,
    ) -> Option<BTreeSet<String>> {
        let branches = match default {
            Some(fallback) => self.shapes.exact_atoms(fallback.ty)?.clone(),
            None if matches!(expr.kind, ExprKind::MapGetRequired { .. }) => BTreeSet::new(),
            None => return None,
        };
        self.with_insertions(cell, key, branches)
    }

    pub(super) fn with_insertions(
        &self,
        cell: usize,
        key: &str,
        mut branches: BTreeSet<String>,
    ) -> Option<BTreeSet<String>> {
        // A getter can precede the first store. The next assignment
        // pass will recheck it. An opaque store cannot be ignored.
        let (_, choices) = self.insertion_history(cell, key)?;
        branches.extend(choices.atoms);
        (!branches.is_empty()).then_some(branches)
    }

    pub(super) fn check_inserted_branches(
        &mut self,
        cell: usize,
        key: String,
        branches: Option<BTreeSet<String>>,
        expr: &TypedExpr,
        failure: &'static str,
    ) -> Result<BTreeSet<String>, crate::diagnostic::Diagnostic> {
        let entry = &mut self.env.cells[cell];
        let EnvKey::Application(app, setting) = &entry.name else {
            unreachable!()
        };
        let Some(branches) = branches else {
            let message = super::unbounded(app, setting, &[key], "An application write");
            return Err(self.reject("EXN-CONFIG-MODULE", message, &expr.span));
        };
        entry.keyword_read = true;
        let owner = self
            .stack
            .last()
            .expect("server dispatch inside a function")
            .instance
            .clone();
        entry.deferred_server_modules.insert(
            (owner.clone(), expr.id.clone(), vec![key]),
            crate::analysis::app_env::DeferredServerModule {
                span: expr.span.clone(),
                branches: branches.clone(),
                failure,
                invalid_exports: Default::default(),
                verified: false,
            },
        );
        self.env
            .local_dispatch
            .uses
            .entry((owner, expr.id.clone()))
            .or_default()
            .extend(branches.iter().cloned());
        Ok(branches)
    }
}

impl Analyzer<'_> {
    pub(super) fn registry_field(
        &self,
        expr: &TypedExpr,
    ) -> Option<(usize, String, BTreeSet<String>)> {
        let Lookup { map, key, .. } = Lookup::read(expr)?;
        let cell = self.written_cell(map)?;
        let key = self.literal_module(key)?;
        let choices = self.field_choices(cell, &key)?;
        // A caller default must not be pruned on a possibly absent key.
        // field_choices requires this key at startup and in every store.
        (!choices.unknown).then_some((cell, key, choices.atoms))
    }
}

mod dispatch;
mod literal;
