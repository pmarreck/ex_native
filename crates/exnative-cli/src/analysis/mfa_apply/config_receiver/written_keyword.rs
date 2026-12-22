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
    let mut changed = false;
    current.retain(|key, names| {
        let Some(extra) = incoming.remove(key) else {
            changed = true;
            return false;
        };
        let before = names.atoms.len();
        names.atoms.extend(extra.atoms);
        changed |= before != names.atoms.len() || extra.unknown && !names.unknown;
        names.unknown |= extra.unknown;
        true
    });
    changed
}

impl Analyzer<'_> {
    pub(super) fn remember_fields(&mut self, cell: usize, value: &TypedExpr) {
        if self.target != Target::Actor {
            return;
        }
        let mut fields = KeywordAssignment::new();
        if let ExprKind::List { items, tail: None } = &value.kind {
            let mut seen = BTreeSet::new();
            for entry in items {
                let ExprKind::Tuple(pair) = &entry.kind else {
                    break;
                };
                let [key, item] = pair.as_slice() else { break };
                let ExprKind::Atom(name) = &key.kind else {
                    break;
                };
                // Keyword.get and fetch! stop on the first matching key.
                // An unknown earlier key may shadow any subsequent pair.
                // A non-atom is not an unknown module name. It invalidates
                // the guarantee, even if a later duplicate is an atom.
                if seen.insert(name) && item.ty.is_atom() {
                    let atoms = self.shapes.exact_atoms(item.ty).cloned();
                    fields.insert(
                        name.clone(),
                        KeywordNames {
                            unknown: atoms.is_none(),
                            atoms: atoms.unwrap_or_default(),
                        },
                    );
                }
            }
        }
        let assignments = &mut self.env.cells[cell].keyword_assignments;
        if let Some(current) = assignments {
            merge(current, fields);
        } else {
            *assignments = Some(fields);
        }
    }

    pub(super) fn written_keyword(&self, expr: &TypedExpr) -> Option<(usize, String)> {
        if self.target != Target::Actor || self.in_loader() {
            return None;
        }
        let (list, key) = self.keyword_input(expr)?;
        let ExprKind::EnvRead {
            cell,
            present,
            absent,
        } = &list.kind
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
        let entry = &self.env.cells[*cell];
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
        self.field_choices(*cell, key)?;
        Some((*cell, key.clone()))
    }

    // Keep bounded alternatives available even when a different write
    // is unbounded. Only the final receiver analysis may rule it out.
    fn field_choices(&self, cell: usize, key: &str) -> Option<KeywordNames> {
        let entry = &self.env.cells[cell];
        let EnvKey::Application(app, setting) = &entry.name else {
            return None;
        };
        let mut names = if self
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
            let values = fields.get(key)?;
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

    pub(in crate::analysis) fn written_directories(
        &mut self,
        expr: &TypedExpr,
        mut providers: Option<BTreeSet<String>>,
    ) -> Result<Option<BTreeSet<String>>, Diagnostic> {
        let mut cells = BTreeSet::new();
        self.module_cells(expr, &mut cells);
        for (cell, origin) in cells {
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
                        .expect("directory lookup inside a function");
                    self.env.cells[cell].deferred_directories.insert(
                        (owner.instance.clone(), expr.id.clone(), keys[0].clone()),
                        crate::analysis::app_env::DeferredDirectory {
                            span: expr.span.clone(),
                            branches: branches.clone(),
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
