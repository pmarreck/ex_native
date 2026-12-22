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

    pub(super) fn in_loader(&self) -> bool {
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
                ReceiverSource::Fixed { key, .. } | ReceiverSource::Startup { key } => vec![key],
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
        let cell = &mut self.env.cells[cell];
        cell.written_by_application = true;
        if let crate::analysis::ExprKind::List { items, tail: None } = &value.kind {
            for item in items {
                if let crate::analysis::ExprKind::Tuple(parts) = &item.kind
                    && let [key, field] = parts.as_slice()
                    && key.ty.is_atom()
                {
                    cell.application_writes
                        .insert((Some(key.ty.canonical_key()), field.ty.canonical_key()));
                }
            }
        }
        cell.application_writes
            .insert((None, value.ty.canonical_key()));
        if let crate::analysis::ExprKind::MapPut { key, value, .. } = &value.kind {
            cell.application_writes
                .insert((Some(key.ty.canonical_key()), value.ty.canonical_key()));
        }
    }
}
