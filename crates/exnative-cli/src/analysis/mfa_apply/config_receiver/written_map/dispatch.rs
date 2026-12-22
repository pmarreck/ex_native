//! An unrestricted atom key can select any field. A finite result
//! type bounds the callback names but does not say which field must be
//! diagnosed. Keep each missing candidate tied to its possible origins.
use super::super::{compiled_module, missing_module};
use super::{Analyzer, BTreeSet, EnvKey, Lookup, Shape, TypedExpr};
use crate::analysis::app_env::DeferredServerModule;
use crate::diagnostic::Diagnostic;
use std::collections::BTreeMap;

impl Analyzer<'_> {
    // Only use this proof for direct projections with a complete,
    // finite inventory. Never guess the source of an unknown name.
    fn callback_fields(
        &self,
        read: &Lookup<'_>,
        cell: usize,
    ) -> Option<BTreeMap<String, BTreeSet<String>>> {
        let keys = self.shapes.exact_atoms(read.key.ty);
        let mut fields = BTreeMap::<String, BTreeSet<String>>::new();
        let mut add = |key: &str, ty| {
            if keys.is_none_or(|k| k.contains(key)) {
                fields
                    .entry(key.to_owned())
                    .or_default()
                    .extend(self.shapes.exact_atoms(ty)?.iter().cloned());
            }
            Some(())
        };
        for (key, &ty) in self.initial_map(cell)? {
            add(key, ty)?;
        }
        let entry = &self.env.cells[cell];
        for (key, value) in &entry.application_writes {
            if let Some(key) = key {
                for field in self.shapes.exact_atoms(key.ty())? {
                    add(field, value.ty())?;
                }
            } else {
                for &member in self.shapes.alternatives(&value.ty()) {
                    match self.shapes.get(member)? {
                        Shape::Map(_, Some(layout)) => {
                            for (key, &ty) in layout {
                                add(key, ty)?;
                            }
                        }
                        Shape::Map(None, None) => {}
                        Shape::Map(_, None)
                            if entry
                                .keyword_assignments
                                .as_ref()
                                .is_some_and(|a| a.updates_same_map) => {}
                        _ => return None,
                    }
                }
            }
        }
        Some(fields)
    }

    pub(in crate::analysis) fn defer_map_callbacks(
        &mut self,
        expr: &TypedExpr,
        names: &mut BTreeSet<String>,
        failure: &'static str,
    ) -> Result<(), Diagnostic> {
        let Some(read) = Lookup::read(expr) else {
            return Ok(());
        };
        let Some((cell, replaced)) = self.keyword_snapshot(read.map) else {
            return Ok(());
        };
        if !replaced.is_empty() {
            return Ok(());
        }
        let unresolved: BTreeSet<_> = names
            .iter()
            .filter(|atom| {
                *atom != "erlang"
                    && !compiled_module(self.project, atom, self.definitions.values().copied())
            })
            .cloned()
            .collect();
        if unresolved.is_empty() {
            return Ok(());
        }
        // A caller default is independent of the configured values.
        // It must keep its own dispatch branch even if it has the same
        // atom as a field that the application overwrote.
        if let Some(default) = read.default
            && self
                .shapes
                .exact_atoms(default.ty)
                .is_none_or(|atoms| !unresolved.is_disjoint(atoms))
        {
            return Ok(());
        }
        let Some(mut fields) = self.callback_fields(&read, cell) else {
            return Ok(());
        };
        fields.retain(|_, atoms| !unresolved.is_disjoint(atoms));
        if !unresolved
            .iter()
            .all(|name| fields.values().any(|atoms| atoms.contains(name)))
        {
            return Ok(());
        }
        let EnvKey::Application(app, key) = &self.env.cells[cell].name else {
            return Ok(());
        };
        names.retain(|name| !unresolved.contains(name));
        if names.is_empty() {
            let (field, atoms) = fields.first_key_value().expect("missing field");
            let name = unresolved.intersection(atoms).next().expect("missing name");
            return Err(self.reject(
                "EXN-CONFIG-MODULE",
                missing_module(app, key, std::slice::from_ref(field), name),
                &expr.span,
            ));
        }
        let owner = self.stack.last().expect("dispatch inside a function");
        for field in fields.into_keys() {
            self.env.cells[cell].deferred_server_modules.insert(
                (owner.instance.clone(), expr.id.clone(), vec![field]),
                DeferredServerModule {
                    span: expr.span.clone(),
                    branches: names.clone(),
                    failure,
                    invalid_exports: Default::default(),
                    verified: false,
                },
            );
        }
        Ok(())
    }
}
