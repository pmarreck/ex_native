//! Trace the configuration cells that can supply the value of a module
//! receiver. A variable version belongs to its current call and clause.
//! Neither an equal atom nor an unrelated read creates a dependency.
use super::super::{Analyzer, ExprKind, FunctionId, TypedExpr};
use crate::diagnostic::Diagnostic;
use std::collections::BTreeSet;

impl Analyzer<'_> {
    // Follow only expressions whose result becomes the module. Walking
    // all descendants would also mark conditions and discarded values.
    fn module_cells(&self, expr: &TypedExpr, out: &mut BTreeSet<usize>) {
        match &expr.kind {
            ExprKind::Block(items) => {
                if let Some(result) = items.last() {
                    self.module_cells(result, out)
                }
            }
            ExprKind::Case { clauses, .. } => {
                for clause in clauses {
                    self.module_cells(&clause.body, out)
                }
            }
            ExprKind::EnvRead { cell, present, .. }
                if matches!(present.kind, ExprKind::EnvValue) =>
            {
                out.insert(*cell);
            }
            ExprKind::Variable(version) => {
                if let Some(cells) = self.env.origins.get(&(self.stack.len(), *version)) {
                    out.extend(cells);
                }
            }
            _ => (),
        }
    }

    pub(in crate::analysis) fn configuration_scope<T>(
        &mut self,
        versions: impl Iterator<Item = u32>,
        value: &TypedExpr,
        body: impl FnOnce(&mut Self) -> T,
    ) -> T {
        if self.project.application_env.is_empty() {
            return body(self);
        }
        let mut cells = BTreeSet::new();
        self.module_cells(value, &mut cells);
        if cells.is_empty() {
            return body(self);
        }
        let depth = self.stack.len();
        let previous: Vec<_> = versions
            .map(|v| {
                let key = (depth, v);
                (key, self.env.origins.insert(key, cells.clone()))
            })
            .collect();
        let result = body(self);
        for (key, old) in previous {
            match old {
                Some(cells) => {
                    self.env.origins.insert(key, cells);
                }
                None => {
                    self.env.origins.remove(&key);
                }
            }
        }
        result
    }

    pub(super) fn configured_receiver(
        &mut self,
        expr: &TypedExpr,
        candidates: &[(String, FunctionId)],
    ) -> Result<(), Diagnostic> {
        let mut cells = BTreeSet::new();
        self.module_cells(expr, &mut cells);
        for cell in cells {
            let entry = &mut self.env.cells[cell];
            let super::super::EnvKey::Application(app, key) = &entry.name else {
                continue;
            };
            let Some(TypedExpr {
                kind: ExprKind::Atom(atom),
                ..
            }) = &entry.initial
            else {
                continue;
            };
            entry.module_receiver = true;
            // A compiled module may lack this particular export. Keep
            // ordinary UndefinedFunctionError semantics in that case.
            if candidates.iter().any(|(name, _)| name == atom)
                || self
                    .definitions
                    .iter()
                    .any(|(id, f)| f.module_atom.as_ref().unwrap_or(&id.module) == atom)
            {
                continue;
            }
            let name = atom
                .strip_prefix("Elixir.")
                .map_or_else(|| format!(":{atom}"), str::to_owned);
            let message = format!(
                r"configuration names module {name}
(config :{app}, :{key}), which is not compiled into this executable

  ExNative compiles a closed world: every module a program can call is built
  into the executable when you compile it. A native executable has no code
  loader, so it cannot load a module at run time the way a BEAM node can.
  This is a deliberate difference from standard Elixir.

  To fix it, do one of these:
  * add {name} to the project or to a dependency the build includes;
  * correct the module name in the configuration;
  * if the module is chosen at run time (config/runtime.exs or an
    environment variable), limit the choice to modules compiled into the
    executable, and name them in build-time configuration.

  See docs/decisions/0011-closed-world-modules.md."
            );
            return Err(self.reject("EXN-CONFIG-MODULE", message, &expr.span));
        }
        Ok(())
    }
}
