//! The generated loader merges singleton lists to implement Config.
//! A list layout can lose the exact module atoms known at the source.
//! Reuse the same assignment history as the final receiver check.
use super::{
    compiled_module, missing_module,
    paths::{Path, Paths},
    unbounded,
};
use crate::analysis::{Analyzer, EnvKey, Type, TypedExpr};
use crate::diagnostic::Diagnostic;
use std::collections::BTreeSet;

impl Analyzer<'_> {
    pub(super) fn boot_paths(&self) -> Paths {
        Paths::from_cells(&self.env.cells)
            .hydrate(&self.env.cells, self.project.runtime_writes.iter())
    }

    pub(in crate::analysis) fn in_loader(&self) -> bool {
        self.stack.first().is_some_and(|frame| {
            Some(&frame.source.module) == self.project.runtime_loader.as_ref()
                && frame.source.name == "load"
        })
    }

    // A root atom may overwrite an initial atom that is never called.
    // Only an assignment with a proven finite domain supplies this fact.
    fn boot_atoms(&mut self, cell: usize) -> Option<Type> {
        if !self.env.cells[cell].layout.is_atom() || !self.boot_writes_root(cell) {
            return None;
        }
        let paths = self.boot_paths();
        let atoms = paths
            .atoms(cell, Path::default())
            .filter(|names| !names.is_empty())?;
        let choices = atoms
            .iter()
            .map(|name| self.shapes.atom(name))
            .collect::<Vec<_>>();
        Some(self.shapes.union(choices))
    }

    // During initial analysis the entry runs before the loader is
    // analyzed. Later passes also include arbitrary application writes.
    pub(in crate::analysis) fn post_boot_read(&mut self, cell: usize, layout: Type) -> Type {
        // A cell created by put_env starts with a placeholder atom
        // until the first environment refinement. Map.fetch needs the
        // map shape to type its {:ok, value} arm on that very pass.
        // The next pass checks the complete set of writes as usual.
        let entry = &self.env.cells[cell];
        if entry.initial.is_none()
            && layout.is_atom()
            && !self.env_layouts.contains_key(&entry.name)
            && let Some(stores) = self.env.writes.get(&entry.name)
            && !stores.is_empty()
            && stores.iter().all(|ty| self.map_layouts(ty).is_some())
        {
            return self.shapes.union(stores.iter());
        }
        if self.project.runtime_loader.is_none() || !layout.is_atom() || self.in_loader() {
            return layout;
        }
        if let Some(ty) = self.env_layouts.get(&self.env.cells[cell].name) {
            return *ty;
        }
        self.boot_atoms(cell).unwrap_or(layout)
    }

    // Keep ordinary writes in the union. The loader's final assignments
    // carry any inherited initial values through Paths::hydrate.
    pub(in crate::analysis) fn boot_write_layout(
        &mut self,
        cell: usize,
        value: &TypedExpr,
    ) -> Type {
        let ty = value.ty;
        if self.stack.len() != 1 || !self.in_loader() {
            self.record_application_write(cell, value);
            return ty;
        }
        if !ty.is_atom() {
            return ty;
        }
        if let Some(choices) = self.boot_atoms(cell) {
            self.env
                .overridden
                .insert(self.env.cells[cell].name.clone());
            return choices;
        }
        ty
    }
    pub(in crate::analysis) fn check_configured_operand(
        &self,
        expr: &TypedExpr,
    ) -> Result<(), Diagnostic> {
        if self.env.cells.is_empty() {
            return Ok(());
        }
        let mut cells = BTreeSet::new();
        self.module_cells(expr, &mut cells);
        if cells.is_empty() {
            return Ok(());
        }
        let paths = self.boot_paths();
        for (cell, projection) in cells {
            let EnvKey::Application(app, key) = &self.env.cells[cell].name else {
                continue;
            };
            use super::ReceiverSource;
            let keys = match projection {
                ReceiverSource::Setting => Vec::new(),
                ReceiverSource::Written { .. }
                | ReceiverSource::Computed { .. }
                | ReceiverSource::MapCandidates(..)
                | ReceiverSource::LookupDefault(_) => continue,
                ReceiverSource::Fixed { key, .. } | ReceiverSource::Startup { key, .. } => {
                    vec![key]
                }
            };
            let Some(atoms) = paths
                .append(Path::default(), &keys)
                .and_then(|path| paths.atoms(cell, path))
            else {
                continue;
            };
            if atoms.is_empty() {
                return Err(self.reject(
                    "EXN-CONFIG-MODULE",
                    unbounded(app, key, &keys, "config/runtime.exs"),
                    &expr.span,
                ));
            }
            for atom in atoms {
                if atom != "erlang"
                    && !compiled_module(self.project, atom, self.definitions.values().copied())
                {
                    return Err(self.reject(
                        "EXN-CONFIG-MODULE",
                        missing_module(app, key, &keys, atom),
                        &expr.span,
                    ));
                }
            }
        }
        Ok(())
    }
}

impl Analyzer<'_> {
    fn boot_writes_root(&self, cell: usize) -> bool {
        let EnvKey::Application(app, key) = &self.env.cells[cell].name else {
            return false;
        };
        self.project
            .runtime_writes
            .iter()
            .any(|write| matches!(write.path.as_slice(), [a,k] if a == app && k == key))
    }

    pub(in crate::analysis) fn has_boot_assignment(&self, cell: usize) -> bool {
        self.project.runtime_loader.is_some() && !self.in_loader() && self.boot_writes_root(cell)
    }

    // The loader still reads the original value while computing
    // replacements, even when application code never sees it.
    pub(in crate::analysis) fn boot_storage(
        &mut self,
        layout: Type,
        initial: Option<&TypedExpr>,
    ) -> Type {
        if self.project.runtime_loader.is_some()
            && let Some(initial) = initial
            && initial.ty.is_atom()
            && layout.is_atom()
        {
            self.shapes.union([initial.ty, layout])
        } else {
            layout
        }
    }
}

impl Analyzer<'_> {
    pub(in crate::analysis) fn record_application_write(&mut self, cell: usize, value: &TypedExpr) {
        self.remember_fields(cell, value);
        let cell = &mut self.env.cells[cell];
        cell.written_by_application = true;
        // The write pass retains keyword order. A union of the literal
        // fields here would reintroduce every shadowed duplicate.
        cell.application_writes
            .insert((None, value.ty.canonical_key()));
        if let crate::analysis::ExprKind::MapPut { key, value, .. } = &value.kind {
            cell.application_writes
                .insert((Some(key.ty.canonical_key()), value.ty.canonical_key()));
        }
    }
}

impl Analyzer<'_> {
    // Only a direct read can discard alternatives. A conditional or a
    // caller's default can return a module unrelated to this setting.
    pub(in crate::analysis) fn written_callback(
        &mut self,
        expr: &TypedExpr,
        names: Option<&BTreeSet<String>>,
        export: Option<(String, usize)>,
        failure: &'static str,
        projected: Option<super::callback::CallbackProjection>,
    ) -> Result<Option<BTreeSet<String>>, Diagnostic> {
        use crate::analysis::{ExprKind, FunctionId};
        let mut written = BTreeSet::new();
        // Registry supplies an export to validate here. GenServer and
        // Supervisor resolve their callbacks during lowering instead.
        // All three need the module choices returned by a local closure.
        let require_proof = projected.is_some();
        let mut branches = BTreeSet::new();
        let mut origins = BTreeSet::new();
        let fields = if let Some(super::callback::CallbackProjection {
            fields,
            literals,
            defaults,
            startup_only,
            tags,
        }) = projected
        {
            for tag in tags {
                let error = self.reject("EXN-GENSERVER", format!("{failure}. Cannot prove which message tagged {tag:?} supplies the callback."), &expr.span);
                self.env
                    .local_dispatch
                    .callback_tags
                    .entry(tag)
                    .or_insert(error);
            }
            for field in startup_only {
                let error = self.reject("EXN-GENSERVER", failure, &expr.span);
                self.env
                    .local_dispatch
                    .startup_only
                    .entry(field)
                    .or_insert(error);
            }
            // The configuration and the fallback can both reach this
            // call without any application write. Trace the fallback
            // at its caller and validate only the configured names here.
            if !defaults.is_empty()
                && fields.keys().any(|(cell, keys)| {
                    let [key] = keys.as_slice() else {
                        return false;
                    };
                    self.runtime_map(*cell).is_some_and(|map| {
                        matches!(map.get(key), Some(crate::direct::BootValue::Partial { .. }))
                    })
                })
            {
                let owner = self.stack.last().expect("dispatch inside a function");
                self.env
                    .local_dispatch
                    .uses
                    .entry((owner.instance.clone(), expr.id.clone()))
                    .or_default()
                    .extend(defaults.iter().cloned());
            }
            branches.extend(defaults);
            // A literal result is independent of the configured fields.
            // Keep its branch even if a write removed an equal module.
            for site in literals {
                branches.insert(site.name.clone());
                origins.insert(site);
            }
            fields
        } else if export.is_some()
            && let Some((cell, key, choices)) = self.registry_field(expr)
        {
            super::callback::CallbackFields::from([((cell, vec![key]), choices)])
        } else {
            let mut origins = BTreeSet::new();
            self.module_cells(expr, &mut origins);
            let Some((cell, super::ReceiverSource::Setting)) =
                origins.first().filter(|_| origins.len() == 1)
            else {
                return Ok(None);
            };
            let entry = &self.env.cells[*cell];
            let EnvKey::Application(app, key) = &entry.name else {
                return Ok(None);
            };
            if !entry.written_by_application || !expr.ty.is_atom() {
                return Ok(None);
            }
            // The first pass may type the read as just the startup atom.
            // Include already seen assignments until layouts converge.
            let mut unknown = false;
            for (field, value) in &entry.application_writes {
                if field.is_none() && value.ty().is_atom() {
                    if let Some(atoms) = self.shapes.exact_atoms(value.ty()) {
                        written.extend(atoms.iter().cloned());
                    } else {
                        unknown = true;
                    }
                }
            }
            if unknown && names.is_none() {
                return Err(self.reject(
                    "EXN-CONFIG-MODULE",
                    unbounded(app, key, &[], "An application write"),
                    &expr.span,
                ));
            }
            if !matches!(&expr.kind, ExprKind::EnvRead { present, absent, .. }
                if matches!(present.kind, ExprKind::EnvValue)
                    && absent.as_deref().is_none_or(|v| matches!(v.kind, ExprKind::Raise(..))))
            {
                return Ok(None);
            }
            let Some(names) = names else { return Ok(None) };
            super::callback::CallbackFields::from([(
                (*cell, Vec::new()),
                names.union(&written).cloned().collect(),
            )])
        };
        let mut errors = std::collections::BTreeMap::new();
        let mut missing = BTreeSet::new();
        for ((cell, keys), candidates) in fields {
            if !matches!(self.env.cells[cell].name, EnvKey::Application(..)) {
                return Ok(None);
            }
            if require_proof {
                // Revisit a captured field if a later call introduces
                // another possible write to the same setting.
                self.env.cells[cell].keyword_read = true;
            }
            if require_proof
                && let [key] = keys.as_slice()
                && (self.callback_has_field(cell, key) == Some(false)
                    || self.non_atom_startup(cell, key))
            {
                // The default is a caller value. Trace its actual returned
                // atom, including through helper calls, without attributing
                // it to an absent key or a non-atom value.
                let owner = self
                    .stack
                    .last()
                    .expect("server dispatch inside a function");
                self.env
                    .local_dispatch
                    .uses
                    .entry((owner.instance.clone(), expr.id.clone()))
                    .or_default()
                    .extend(candidates.iter().cloned());
                if self
                    .insertion_history(cell, key)
                    .is_some_and(|(_, writes)| !writes.unknown && writes.atoms.is_empty())
                {
                    branches.extend(candidates);
                    continue;
                }
            }
            if require_proof
                && candidates.is_empty()
                && let [key] = keys.as_slice()
                && self.runtime_map(cell).is_some_and(|map| {
                    matches!(map.get(key), Some(crate::direct::BootValue::Dynamic))
                })
                && let EnvKey::Application(app, setting) = &self.env.cells[cell].name
            {
                let message = unbounded(app, setting, &keys, "config/runtime.exs");
                return Err(self.reject("EXN-CONFIG-MODULE", message, &expr.span));
            }
            if require_proof
                && candidates.is_empty()
                && let [key] = keys.as_slice()
                && self
                    .insertion_history(cell, key)
                    .is_some_and(|(_, writes)| writes.unknown)
                && let EnvKey::Application(app, setting) = &self.env.cells[cell].name
            {
                let message = unbounded(app, setting, &keys, "An application write");
                return Err(self.reject("EXN-CONFIG-MODULE", message, &expr.span));
            }
            let mut invalid_exports = std::collections::BTreeMap::new();
            for atom in candidates {
                if atom != "erlang"
                    && !compiled_module(self.project, &atom, self.definitions.values().copied())
                {
                    missing.insert((!written.contains(&atom), cell, keys.clone(), atom));
                    continue;
                }
                if let Some((function, arity)) = &export {
                    let target = FunctionId::new(&self.project.module_id(&atom), function, *arity);
                    if let Err(error) = self.resolve_call(&target, true, &expr.span) {
                        if error.code != "EXN-CALL" {
                            return Err(error);
                        }
                        invalid_exports.insert(atom, error);
                        continue;
                    }
                }
                branches.insert(atom);
            }
            errors.insert((cell, keys), invalid_exports);
        }
        // Without a viable branch we cannot lower dispatch. Report a
        // missing written module before an incompatible startup export.
        if branches.is_empty() {
            if let Some((_, cell, keys, atom)) = missing.first()
                && let EnvKey::Application(app, key) = &self.env.cells[*cell].name
            {
                return Err(self.reject(
                    "EXN-CONFIG-MODULE",
                    missing_module(app, key, keys, atom),
                    &expr.span,
                ));
            }
            if let Some(error) = errors
                .into_values()
                .flat_map(|exports| exports.into_values())
                .next()
            {
                return Err(error);
            }
            return Ok(None);
        }
        if !require_proof
            && missing.is_empty()
            && errors
                .iter()
                .all(|((_, keys), exports)| !keys.is_empty() && exports.is_empty())
        {
            return Ok(None);
        }
        let owner = self.stack.last().expect("dispatch inside a function");
        for ((cell, keys), invalid_exports) in errors {
            self.env.cells[cell].deferred_server_modules.insert(
                (owner.instance.clone(), expr.id.clone(), keys),
                crate::analysis::app_env::DeferredServerModule {
                    span: expr.span.clone(),
                    branches: branches.clone(),
                    failure,
                    invalid_exports,
                    verified: false,
                },
            );
        }
        self.env.local_dispatch.origins.extend(origins);
        Ok(Some(branches))
    }
}
