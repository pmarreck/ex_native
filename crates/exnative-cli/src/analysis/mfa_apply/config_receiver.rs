//! Trace the configuration cells that can supply the value of a module
//! receiver. A variable version belongs to its current call and clause.
//! Neither an equal atom nor an unrelated read creates a dependency.
#[cfg(feature = "independent")]
mod boot;
mod flow;
mod pair;
mod paths;
mod sources;
#[cfg(feature = "independent")]
mod startup_keyword;
#[cfg(feature = "independent")]
mod written_keyword;

use super::super::{Analyzer, ExprKind, FunctionId, TypedExpr};
use crate::analysis::app_env::ReceiverSource;
use crate::diagnostic::Diagnostic;
use crate::wire::{Function, Project};
use std::collections::BTreeSet;

// Empty source modules have no Function record. Use their exact declared
// atoms, including the Elixir prefix. The reflection inventory is wider:
// it also contains library modules without a linked implementation.
fn compiled_module<'a>(
    project: &Project,
    atom: &str,
    mut definitions: impl Iterator<Item = &'a Function>,
) -> bool {
    #[cfg(feature = "independent")]
    if project.source_modules.contains(atom) {
        return true;
    }
    #[cfg(not(feature = "independent"))]
    let _ = project;
    definitions.any(|f| f.module_atom.as_ref().unwrap_or(&f.module) == atom)
}

impl Analyzer<'_> {
    // Follow only expressions whose result becomes the module. Walking
    // all descendants would also mark conditions and discarded values.
    pub(in crate::analysis) fn module_cells(
        &self,
        expr: &TypedExpr,
        out: &mut crate::analysis::app_env::ReceiverOrigins,
    ) {
        match &expr.kind {
            ExprKind::Block(items) => {
                if let Some(result) = items.last() {
                    self.module_cells(result, out)
                }
            }
            ExprKind::Case { clauses, .. } => {
                for clause in clauses {
                    let mut branch = BTreeSet::new();
                    self.module_cells(&clause.body, &mut branch);
                    for (cell, source) in branch {
                        // Another branch may supply a value unrelated to
                        // configuration. A branch alone cannot bound it.
                        #[cfg(feature = "independent")]
                        let source = match source {
                            ReceiverSource::Written { key, .. } => {
                                ReceiverSource::Written { key, direct: false }
                            }
                            other => other,
                        };
                        out.insert((cell, source));
                    }
                }
            }
            ExprKind::EnvRead { cell, present, .. }
                if matches!(present.kind, ExprKind::EnvValue) =>
            {
                out.insert((*cell, ReceiverSource::Setting));
            }
            ExprKind::Tuple(fields)
                if fields.len() == 3 && expr.first_tuple_atom() == Some("via") =>
            {
                self.module_cells(&fields[1], out)
            }
            ExprKind::Variable(version) => {
                if let Some(cells) =
                    self.env
                        .origins
                        .get(&(self.stack.len(), *version))
                        .or_else(|| {
                            self.stack
                                .last()?
                                .read_parameters
                                .receiver_cells
                                .get(version)
                        })
                {
                    out.extend(cells.iter().cloned());
                }
            }
            ExprKind::KeywordGet { .. } | ExprKind::Call(..) => {
                if let Some(origin) = self.keyword_origin(expr) {
                    out.insert(origin);
                    #[cfg(feature = "independent")]
                    return;
                }
                #[cfg(feature = "independent")]
                if let Some((cell, entries)) = self.computed_keywords(expr) {
                    out.extend(
                        entries
                            .into_iter()
                            .map(|(key, atom)| (cell, ReceiverSource::Fixed { key, atom })),
                    );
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
        if self.project.application_env.is_empty() && self.project.applications.is_empty() {
            return body(self);
        }
        let mut cells = BTreeSet::new();
        self.module_cells(value, &mut cells);
        let keys = self.read_key_choices(value);
        if cells.is_empty() && keys.is_none() {
            return body(self);
        }
        let depth = self.stack.len();
        let previous: Vec<_> = versions
            .map(|v| {
                let key = (depth, v);
                let choices = keys
                    .as_ref()
                    .and_then(|values| self.env.read_keys.insert(key, values.clone()));
                (key, self.env.origins.insert(key, cells.clone()), choices)
            })
            .collect();
        let result = body(self);
        for (key, old, choices) in previous {
            if let Some(old_keys) = choices {
                self.env.read_keys.insert(key, old_keys);
            } else if keys.is_some() {
                self.env.read_keys.remove(&key);
            }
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

    pub(in crate::analysis) fn configured_receiver(
        &mut self,
        expr: &TypedExpr,
        candidates: &[(String, FunctionId)],
    ) -> Result<(), Diagnostic> {
        // Startup can replace the initial setting. Defer validation until
        // the whole-program pass sees the selected runtime configuration.
        #[cfg(feature = "independent")]
        if self.project.runtime_loader.is_some() {
            return Ok(());
        }
        let mut cells = BTreeSet::new();
        self.module_cells(expr, &mut cells);
        for (cell, projection) in cells {
            let entry = &mut self.env.cells[cell];
            let super::super::EnvKey::Application(app, key) = &entry.name else {
                continue;
            };
            let (keys, atom) = match &projection {
                ReceiverSource::Fixed { key, atom } => (vec![key.clone()], atom),
                #[cfg(feature = "independent")]
                ReceiverSource::Written { .. } => continue,
                #[cfg(feature = "independent")]
                ReceiverSource::Startup { .. } => unreachable!("loader validation is deferred"),
                ReceiverSource::Setting => {
                    let Some(TypedExpr {
                        kind: ExprKind::Atom(atom),
                        ..
                    }) = &entry.initial
                    else {
                        continue;
                    };
                    (Vec::new(), atom)
                }
            };
            entry
                .module_receivers
                .entry(keys.clone())
                .or_default()
                .insert(atom.clone());
            // A compiled module may lack this particular export. Keep
            // ordinary UndefinedFunctionError semantics in that case.
            if candidates.iter().any(|(name, _)| name == atom)
                || compiled_module(self.project, atom, self.definitions.values().copied())
            {
                continue;
            }
            let message = missing_module(app, key, &keys, atom);
            return Err(self.reject("EXN-CONFIG-MODULE", message, &expr.span));
        }
        Ok(())
    }
}

fn setting(app: &str, key: &str, keys: &[String]) -> String {
    let mut label = format!("config :{app}, :{key}");
    if !keys.is_empty() {
        label.push_str(&format!(", key path [:{}]", keys.join(", :")));
    }
    label
}

fn unbounded(app: &str, key: &str, keys: &[String], source: &str) -> String {
    let label = setting(app, key, keys);
    format!(
        r"{source} computes a module for
({label}) whose possible names are unknown at build time

  A module chosen at run time must come from a set compiled into the
  executable. ExNative cannot load additional modules after startup.

  Limit the choice to modules compiled into the executable and name
  them in build-time configuration.

  See docs/decisions/0011-closed-world-modules.md."
    )
}

fn missing_module(app: &str, key: &str, keys: &[String], atom: &str) -> String {
    let label = setting(app, key, keys);
    let name = atom
        .strip_prefix("Elixir.")
        .map_or_else(|| format!(":{atom}"), str::to_owned);
    format!(
        r"configuration names module {name}
({label}), which is not compiled into this executable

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
    )
}
