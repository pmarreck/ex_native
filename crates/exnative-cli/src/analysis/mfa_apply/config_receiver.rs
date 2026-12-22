//! Trace the configuration cells that can supply the value of a module
//! receiver. A variable version belongs to its current call and clause.
//! Neither an equal atom nor an unrelated read creates a dependency.
#[cfg(feature = "independent")]
mod boot;
#[cfg(feature = "independent")]
mod callback;
#[cfg(feature = "independent")]
mod computed;
mod flow;
mod pair;
mod paths;
mod sources;
#[cfg(feature = "independent")]
mod startup_keyword;
mod variants;
#[cfg(feature = "independent")]
mod written_keyword;
#[cfg(feature = "independent")]
mod written_map;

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
    // A helper can return the entire list instead of a projected field.
    // The caller still evaluates the call. Inspect only an actual read,
    // never a callee variable that shares a number with a caller binding.
    #[cfg(feature = "independent")]
    fn getter_read<'a>(&'a self, value: &'a TypedExpr) -> &'a TypedExpr {
        let mut current = value;
        // Forwarders can form a cycle. Only follow completed instances
        // and stop after at most one pass through the function table.
        for _ in 0..self.lowered.len() {
            let ExprKind::Call(id, _) = &current.kind else {
                break;
            };
            let Some(function) = self.lowered.get(id) else {
                break;
            };
            match &function.body.kind {
                ExprKind::EnvRead { .. } => return &function.body,
                ExprKind::Call(_, args) if args.is_empty() => current = &function.body,
                _ => break,
            }
        }
        value
    }

    // Record only a lookup that supplies the whole result. A tuple
    // containing a module, a discarded call and one arm of a conditional
    // cannot establish the callback of a caller. Active recursive calls
    // have no completed result to reuse.
    #[cfg(feature = "independent")]
    pub(in crate::analysis) fn remember_returned_projection(
        &mut self,
        instance: &FunctionId,
        body: &TypedExpr,
    ) {
        if self.target != crate::analysis::Target::Actor || self.env.cells.is_empty() {
            return;
        }
        let mut result = body;
        while let ExprKind::Block(items) = &result.kind {
            let Some(last) = items.last() else { return };
            result = last;
        }
        if !matches!(
            result.kind,
            ExprKind::Call(..) | ExprKind::KeywordGet { .. }
        ) {
            return;
        }
        let mut origins = BTreeSet::new();
        self.module_cells(result, &mut origins);
        if !origins.is_empty() {
            self.env
                .returned_projections
                .insert(instance.clone(), origins);
        }
    }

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
                #[cfg(feature = "independent")]
                if let Some(input) = flow::printed(expr) {
                    self.module_cells(input, out);
                    return;
                }
                #[cfg(feature = "independent")]
                if let Some(origin) = self.map_origin(expr) {
                    out.insert(origin);
                    return;
                }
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
                            ReceiverSource::Computed { keys, .. } => ReceiverSource::Computed {
                                keys,
                                direct: false,
                            },
                            ReceiverSource::Startup { key, .. } => {
                                ReceiverSource::Startup { key, direct: false }
                            }
                            ReceiverSource::Fixed { key, atom, .. } => ReceiverSource::Fixed {
                                key,
                                atom,
                                direct: false,
                            },
                            ReceiverSource::Setting | ReceiverSource::LookupDefault(_) => source,
                            ReceiverSource::MapCandidates(key, _) => {
                                ReceiverSource::MapCandidates(key, None)
                            }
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
            #[cfg(feature = "independent")]
            ExprKind::MapGet { .. } | ExprKind::MapGetRequired { .. } => {
                out.extend(self.map_origin(expr));
            }
            ExprKind::KeywordGet { .. } | ExprKind::Call(..) => {
                #[cfg(feature = "independent")]
                if let ExprKind::Call(id, _) = &expr.kind
                    && let Some(origins) = self.env.returned_projections.get(id)
                {
                    for (cell, origin) in origins {
                        // An earlier call can lower the same getter before
                        // the first write, even when it only prints the result.
                        // The cached projection identifies a key, not a value
                        // that every later invocation is guaranteed to read.
                        let projection = match origin {
                            ReceiverSource::Fixed { key, direct, .. }
                            | ReceiverSource::Startup { key, direct }
                                if self.env.cells[*cell].written_by_application =>
                            {
                                ReceiverSource::Written {
                                    key: key.clone(),
                                    direct: *direct,
                                }
                            }
                            _ => origin.clone(),
                        };
                        out.insert((*cell, projection));
                    }
                    return;
                }
                if let Some(origin) = self.keyword_origin(expr) {
                    out.insert(origin);
                    #[cfg(feature = "independent")]
                    return;
                }
                #[cfg(feature = "independent")]
                if let Some(selection) = self.computed_written(expr) {
                    out.insert((
                        selection.cell,
                        ReceiverSource::Computed {
                            keys: selection.keys,
                            direct: true,
                        },
                    ));
                } else if let Some(selection) = self.computed_startup(expr) {
                    if selection.can_default {
                        out.extend(self.lookup_default(expr));
                    }
                    out.extend(selection.keys.into_iter().map(|key| {
                        (
                            selection.cell,
                            ReceiverSource::Startup { key, direct: false },
                        )
                    }));
                } else if let Some((cell, entries)) = self.computed_keywords(expr) {
                    out.extend(entries.into_iter().map(|(key, atom)| {
                        (
                            cell,
                            ReceiverSource::Fixed {
                                key,
                                atom,
                                direct: false,
                            },
                        )
                    }));
                } else {
                    // A fixed or computed projection above proves the field
                    // exists. A remaining get can return its default.
                    out.extend(self.lookup_default(expr));
                }
            }
            _ => (),
        }
    }

    #[cfg(feature = "independent")]
    fn lookup_default(&self, expr: &TypedExpr) -> Option<(usize, ReceiverSource)> {
        let ExprKind::KeywordGet {
            list,
            default: Some(value),
            ..
        } = &expr.kind
        else {
            return None;
        };
        let cell = self
            .written_cell(list)
            .or_else(|| self.startup_cell(list))?;
        Self::default_origin(cell, value)
    }
    #[cfg(feature = "independent")]
    fn default_origin(cell: usize, value: &TypedExpr) -> Option<(usize, ReceiverSource)> {
        let ExprKind::Atom(name) = &value.kind else {
            return None;
        };
        Some((
            cell,
            ReceiverSource::LookupDefault(crate::analysis::app_env::WrittenAtom {
                map_default: None,
                name: name.clone(),
                file: value.span.file.clone(),
                line: value.span.line as usize,
                column: value.span.column as usize,
            }),
        ))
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
                ReceiverSource::Fixed { key, atom, .. } => (vec![key.clone()], atom),
                #[cfg(feature = "independent")]
                ReceiverSource::Written { .. }
                | ReceiverSource::Computed { .. }
                | ReceiverSource::MapCandidates(..)
                | ReceiverSource::LookupDefault(_) => continue,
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

// One equivalence class for keys outside the finite set of literals.
// No atom can contain 256 characters. Keep this path component out of
// user-facing labels and never intern it in the application atom table.
const COMPUTED_FIELD: &str = match std::str::from_utf8(&[0; 256]) {
    Ok(field) => field,
    Err(_) => unreachable!(),
};

// Tuple slots and map keys share the finite path vocabulary. The
// reserved prefix cannot be an atom, including a user-written key such
// as :"elem(1)". Keep the slot number zero-based, like Kernel.elem/2.
fn tuple_slot(index: usize) -> String {
    format!("{COMPUTED_FIELD}{index}")
}

fn slot_index(component: &str) -> Option<usize> {
    component.strip_prefix(COMPUTED_FIELD)?.parse().ok()
}

fn setting(app: &str, key: &str, keys: &[String]) -> String {
    let mut label = format!("config :{app}, :{key}");
    if !keys.is_empty() {
        let fields = keys
            .iter()
            .map(|field| {
                if field == COMPUTED_FIELD {
                    "<computed>".to_owned()
                } else if let Some(index) = slot_index(field) {
                    format!("elem({index})")
                } else {
                    format!(":{field}")
                }
            })
            .collect::<Vec<_>>();
        label.push_str(&format!(", key path [{}]", fields.join(", ")));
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
