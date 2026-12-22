//! A computed fetch! can select an inherited configuration entry or a
//! replacement. Resolve both against the same final loader state.
use super::{Analyzer, ExprKind, TypedExpr, paths::Path};
use crate::analysis::{EnvKey, Target};
use crate::direct::BootValue;
use std::collections::BTreeSet;

pub(super) struct Selection {
    pub cell: usize,
    pub keys: BTreeSet<String>,
    pub atoms: BTreeSet<String>,
    pub can_default: bool,
}

struct Inventory {
    guaranteed: BTreeSet<String>,
    keys: BTreeSet<String>,
    merged: bool,
    non_atoms: BTreeSet<String>,
}
impl Analyzer<'_> {
    fn inventory(&self, cell: usize) -> Option<Inventory> {
        let entry = &self.env.cells[cell];
        let EnvKey::Application(app, setting) = &entry.name else {
            return None;
        };
        if self.env_lifecycle.contains(app) || self.env.lifecycle.contains(app) {
            return None;
        }

        let mut guaranteed = BTreeSet::new();
        let mut non_atoms = BTreeSet::new();
        if let Some(value) = &entry.initial {
            let ExprKind::List { items, tail: None } = &value.kind else {
                return None;
            };
            for item in items {
                let ExprKind::Tuple(pair) = &item.kind else {
                    return None;
                };
                let [k, v] = pair.as_slice() else { return None };
                let ExprKind::Atom(k) = &k.kind else {
                    return None;
                };
                if guaranteed.insert(k.clone()) && !v.ty.is_atom() {
                    // A later duplicate cannot establish an atom proof.
                    non_atoms.insert(k.clone());
                }
            }
        }
        let mut keys = guaranteed.clone();
        let mut merged = false;
        for write in self.project.runtime_writes.iter() {
            match write.path.as_slice() {
                [a, k] if a == app && k == setting => {
                    // An arbitrary replacement may introduce unseen keys.
                    if !matches!(write.value, BootValue::Keyword) {
                        return None;
                    }
                    merged = true;
                }
                [a, k, field] if a == app && k == setting => {
                    keys.insert(field.clone());
                    if !write.optional {
                        guaranteed.insert(field.clone());
                        // A required keyword merge replaces every initial
                        // occurrence of this key. Optional assignments can
                        // leave a numeric first value in place. Paths still
                        // checks the first matching value in the new list.
                        if matches!(write.value, BootValue::Choices(_)) {
                            non_atoms.remove(field);
                        }
                    }
                }
                _ => {}
            }
        }
        Some(Inventory {
            guaranteed,
            keys,
            merged,
            non_atoms,
        })
    }
    pub(super) fn computed_startup(&self, expr: &TypedExpr) -> Option<Selection> {
        if self.project.runtime_loader.is_none()
            || self.target != Target::Actor
            || self.keyword_input(expr).is_some()
        {
            return None;
        }
        let (list, key) = self.keyword_operands(expr)?;
        let cell = self.startup_cell(list)?;
        let Inventory {
            guaranteed,
            mut keys,
            merged,
            non_atoms,
        } = self.inventory(cell)?;
        if !merged {
            return None;
        }
        let choices = self
            .read_key_choices(key)
            .or_else(|| self.shapes.exact_atoms(key.ty).cloned());
        if let Some(names) = &choices {
            keys.retain(|k| names.contains(k));
        }
        if !keys.is_disjoint(&non_atoms) {
            return None;
        }
        // A missing fetch! raises before dispatch. A missing get returns a
        // fallback, even when an optional write mentioned the requested key.
        let mut atoms = BTreeSet::new();
        let mut can_default = false;
        if let ExprKind::KeywordGet { default, .. } = &expr.kind
            && (choices
                .as_ref()
                .is_none_or(|names| keys.len() != names.len())
                || keys.iter().any(|k| !guaranteed.contains(k)))
        {
            // Preserve the original lookup and its eager argument evaluation.
            // Only a literal default has no additional configuration origins.
            let ExprKind::Atom(fallback) = &default.as_deref()?.kind else {
                return None;
            };
            can_default = true;
            atoms.insert(fallback.clone());
        }
        if keys.is_empty() {
            return None;
        }
        let paths = self.boot_paths();
        for k in &keys {
            let path = paths.append(Path::default(), std::slice::from_ref(k))?;
            let values = paths.atoms(cell, path)?;
            if values.is_empty() {
                // Keep all origins for the unbounded-module diagnostic.
                atoms.clear();
                break;
            }
            atoms.extend(values.iter().cloned());
        }
        Some(Selection {
            cell,
            keys,
            atoms,
            can_default,
        })
    }
}

use crate::wire::KeywordNames;
use std::collections::BTreeMap;

struct Fields {
    possible: BTreeMap<String, KeywordNames>,
    guaranteed: BTreeSet<String>,
}

impl Analyzer<'_> {
    // The list's element layout loses both key identity and ordering.
    // Establish a complete inventory before bounding a nonliteral key.
    fn written_fields(
        &self,
        cell: usize,
        selected: Option<&BTreeSet<String>>,
        include_initial: bool,
    ) -> Option<Fields> {
        let entry = &self.env.cells[cell];
        let EnvKey::Application(app, setting) = &entry.name else {
            return None;
        };
        let Inventory {
            mut guaranteed,
            keys,
            non_atoms,
            ..
        } = self.inventory(cell)?;
        let mut possible = BTreeMap::new();
        if !keys.is_empty() {
            let paths = self.boot_paths();
            for key in keys {
                if selected.is_some_and(|names| !names.contains(&key)) {
                    continue;
                }
                if non_atoms.contains(&key) {
                    return None;
                }
                let path = paths.append(Path::default(), std::slice::from_ref(&key))?;
                let values = paths.atoms(cell, path)?;
                possible.insert(
                    key,
                    KeywordNames {
                        atoms: values.iter().cloned().collect(),
                        unknown: values.is_empty(),
                    },
                );
            }
        }
        let previous = self
            .project
            .mutable_settings
            .as_ref()?
            .get(&(app.clone(), setting.clone()));
        let mut writes = entry.keyword_assignments.iter().chain(previous).peekable();
        if !include_initial {
            writes.peek()?;
        }
        for write in writes {
            guaranteed.retain(|k| write.guaranteed.contains_key(k));
            // With fetch!, an absent field raises before dispatch. A
            // present non-atom is different and must block that key even
            // when a different assignment supplied a module.
            if !write.non_atoms.is_empty()
                && selected.is_none_or(|names| !write.non_atoms.is_disjoint(names))
            {
                return None;
            }
            // Unknown keys can still follow a proven first occurrence.
            let available = match &write.possible {
                Some(all) => all,
                None if selected?
                    .iter()
                    .all(|name| write.guaranteed.contains_key(name)) =>
                {
                    &write.guaranteed
                }
                None => return None,
            };
            for (name, values) in available {
                if selected.is_some_and(|names| !names.contains(name)) {
                    continue;
                }
                possible
                    .entry(name.clone())
                    .and_modify(|old| {
                        old.include(values.clone());
                    })
                    .or_insert_with(|| values.clone());
            }
        }
        Some(Fields {
            possible,
            guaranteed,
        })
    }

    pub(super) fn computed_written(&self, expr: &TypedExpr) -> Option<Selection> {
        if self.target != Target::Actor || self.in_loader() || self.keyword_input(expr).is_some() {
            return None;
        }
        let (list, key) = self.keyword_operands(expr)?;
        let choices = self
            .read_key_choices(key)
            .or_else(|| self.shapes.exact_atoms(key.ty).cloned());
        // For a mixed list, keep the stored value's full layout and only
        // narrow dispatch on the explicitly known keys. This also handles
        // a first read before a later write is discovered.
        let mixed = !expr.ty.is_atom();
        if mixed && choices.is_none() {
            return None;
        }
        // get/2 includes nil in its result layout even when the selected
        // fields always exist. Prove their presence on the first read so
        // analysis can reach later writes and reconsider that guarantee.
        let initial =
            mixed || matches!(expr.kind, ExprKind::KeywordGet { .. }) && choices.is_some();
        let cell = self.written_cell(list).or_else(|| {
            if initial {
                self.startup_cell(list)
            } else {
                None
            }
        })?;
        let fields = self.written_fields(cell, choices.as_ref(), initial)?;
        if matches!(expr.kind, ExprKind::KeywordGet { .. })
            && !choices.as_ref()?.is_subset(&fields.guaranteed)
        {
            return None;
        }
        if fields.possible.is_empty() {
            return None;
        }
        let atoms = if fields.possible.values().any(|v| v.unknown) {
            BTreeSet::new()
        } else {
            fields
                .possible
                .values()
                .flat_map(|v| v.atoms.iter().cloned())
                .collect()
        };
        Some(Selection {
            cell,
            keys: fields.possible.into_keys().collect(),
            can_default: false,
            atoms,
        })
    }

    pub(super) fn computed_server_modules(
        &mut self,
        cell: usize,
        keys: BTreeSet<String>,
        expr: &TypedExpr,
        providers: Option<BTreeSet<String>>,
        direct: bool,
        failure: &'static str,
    ) -> Result<Option<BTreeSet<String>>, crate::diagnostic::Diagnostic> {
        use super::{compiled_module, missing_module, unbounded};
        let possible = if let Some(fields) = self.written_fields(cell, Some(&keys), true) {
            fields.possible
        } else if keys.iter().all(|key| self.map_choices(cell, key).is_some()) {
            let mut possible = BTreeMap::new();
            for key in &keys {
                let Some(values) = self.field_choices(cell, key) else {
                    return Ok(providers);
                };
                possible.insert(key.clone(), values);
            }
            possible
        } else {
            return Ok(providers);
        };
        let EnvKey::Application(app, setting) = &self.env.cells[cell].name else {
            return Ok(providers);
        };
        let compiled = |name: &String| {
            name == "erlang"
                || compiled_module(self.project, name, self.definitions.values().copied())
        };
        if providers.as_ref().is_some_and(|p| p.iter().all(compiled)) {
            return Ok(providers);
        }
        let mut atoms = BTreeSet::new();
        let mut error = None;
        for k in &keys {
            let Some(field) = possible.get(k) else {
                return Ok(providers);
            };
            let path = std::slice::from_ref(k);
            if field.unknown {
                error = Some(unbounded(app, setting, path, "An application write"));
            } else if let Some(missing) = field.atoms.iter().find(|v| !compiled(v)) {
                error = Some(missing_module(app, setting, path, missing));
            }
            atoms.extend(field.atoms.iter().cloned());
        }
        if direct
            && providers
                .as_ref()
                .is_none_or(|names| names.is_subset(&atoms))
        {
            let mut branches = providers.clone().unwrap_or(atoms);
            branches.retain(compiled);
            if !branches.is_empty() {
                let owner = self
                    .stack
                    .last()
                    .expect("server dispatch inside a function");
                for key in keys {
                    // Only a field with an omitted candidate needs a flow
                    // proof. A fetch! of a removed optional key raises.
                    // All values of a fully covered field already have arms,
                    // even if that field has disappeared at this lookup.
                    let field = &possible[&key];
                    if !field.unknown && field.atoms.is_subset(&branches) {
                        continue;
                    }
                    self.env.cells[cell].deferred_server_modules.insert(
                        (owner.instance.clone(), expr.id.clone(), vec![key]),
                        crate::analysis::app_env::DeferredServerModule {
                            span: expr.span.clone(),
                            branches: branches.clone(),
                            failure,
                            invalid_exports: Default::default(),
                            verified: false,
                        },
                    );
                }
                return Ok(Some(branches));
            }
        }
        if let Some(message) = error {
            return Err(self.reject("EXN-CONFIG-MODULE", message, &expr.span));
        }
        // A projection may prove less than the type of the receiver.
        // Keep all its candidates when this origin cannot narrow them.
        Ok(providers)
    }
}
