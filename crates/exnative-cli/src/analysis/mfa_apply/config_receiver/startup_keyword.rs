//! A known keyword entry survives Config's recursive merge. Never
//! specialize a mutable application setting to its startup value.
use super::paths::Path;
use crate::analysis::{Analyzer, EnvKey, ExprKind, FunctionId, Program, Target, Type, TypedExpr};
use crate::diagnostic::Diagnostic;
use crate::wire::{Function, Project};

impl Analyzer<'_> {
    pub(super) fn startup_keyword(&self, expr: &TypedExpr) -> Option<(usize, String)> {
        self.project.runtime_loader.as_ref()?;
        let (list, key) = self.keyword_input(expr)?;
        let cell = self.startup_cell(list)?;
        self.startup_supplies(cell, key)
            .then(|| (cell, key.clone()))
    }

    pub(super) fn startup_cell(&self, list: &TypedExpr) -> Option<usize> {
        if self.in_loader() {
            return None;
        }
        let ExprKind::EnvRead {
            cell,
            present,
            absent,
        } = &self.getter_read(list).kind
        else {
            return None;
        };
        // A missing fetch_env! raises, so only its present arm can
        // supply a module. A default value could be a different provider.
        if absent
            .as_deref()
            .is_some_and(|other| !matches!(other.kind, ExprKind::Raise(..)))
        {
            return None;
        }
        if !matches!(present.kind, ExprKind::EnvValue) {
            return None;
        }
        let entry = &self.env.cells[*cell];
        let EnvKey::Application(app, setting) = &entry.name else {
            return None;
        };
        if entry.written_by_application
            || self
                .project
                .mutable_settings
                .as_ref()?
                .contains_key(&(app.clone(), setting.clone()))
        {
            return None;
        }
        Some(*cell)
    }

    pub(super) fn startup_supplies(&self, cell: usize, key: &str) -> bool {
        let entry = &self.env.cells[cell];
        let EnvKey::Application(app, setting) = &entry.name else {
            return false;
        };
        // A missing key can reach Keyword.get's fallback unless the
        // loader always sets it. A later replacement of the parent
        // invalidates that proof, even when the replacement is optional.
        let mut assigned = false;
        let mut written = false;
        let mut preserves_initial = true;
        for write in self.project.runtime_writes.iter() {
            match write.path.as_slice() {
                [a, k] if a == app && k == setting => {
                    // A keyword merge can leave this exact field untouched,
                    // even when the incoming list is empty.
                    written = true;
                    if !matches!(write.value, crate::direct::BootValue::Keyword) {
                        assigned = false;
                        preserves_initial = false;
                    }
                }
                [a, k, field] if a == app && k == setting && field == key => {
                    written = true;
                    assigned |= !write.optional
                        && !matches!(write.value, crate::direct::BootValue::Partial { .. });
                }
                _ => {}
            }
        }
        if !written || (!assigned && !preserves_initial) {
            return false;
        }
        if assigned {
            return true;
        }

        // An optional write is also safe if this exact key starts
        // with an atom. The joined choices include that initial value.
        let Some(ExprKind::List { items, tail: None }) = entry.initial.as_ref().map(|e| &e.kind)
        else {
            return false;
        };
        for item in items {
            let ExprKind::Tuple(pair) = &item.kind else {
                return false;
            };
            let [k, v] = pair.as_slice() else {
                return false;
            };
            if matches!(&k.kind,ExprKind::Atom(name) if name==key) {
                let ExprKind::Atom(_) = &v.kind else {
                    return false;
                };
                return true;
            }
        }
        false
    }

    pub(super) fn startup_keyword_type(&mut self, cell: usize, key: String) -> Option<Type> {
        self.env.cells[cell].keyword_read = true;
        let paths = self.boot_paths();
        let path = paths.append(Path::default(), &[key])?;
        let names = paths.atoms(cell, path)?;
        if names.is_empty() {
            return Some(Type::ATOM);
        }
        let choices = names
            .iter()
            .map(|name| self.shapes.atom(name))
            .collect::<Vec<_>>();
        Some(self.shapes.union(choices))
    }
}

impl Project {
    // Entry analysis can encounter a read before a later write, and
    // equal storage layouts cannot prove that the value stayed fixed.
    // Inspect reached code and withdraw the proof for each such cell.
    // Each extra pass discovers a setting, loses a guaranteed key,
    // or widens the possible names for a key in the finite input.
    pub(crate) fn analyze_configured(
        &mut self,
        definitions: &[Function],
        entry: FunctionId,
        target: Target,
    ) -> Result<Program, Diagnostic> {
        self.mutable_settings = Some(Default::default());
        loop {
            let program = crate::analysis::analyze(definitions, self, entry.clone(), target)?;
            let settings = self.mutable_settings.as_mut().expect("configured analysis");
            let mut changed = false;
            for cell in &program.application_env {
                if cell.written_by_application
                    && let EnvKey::Application(app, key) = &cell.name
                    && (cell.keyword_read
                        || self
                            .runtime_writes
                            .iter()
                            .any(|w| matches!(w.path.as_slice(), [a,k,_] if a==app && k==key)))
                {
                    let id = (app.clone(), key.clone());
                    let writes = cell.keyword_assignments.clone().unwrap_or_default();
                    match settings.entry(id) {
                        std::collections::btree_map::Entry::Vacant(slot) => {
                            slot.insert(writes);
                            changed = true;
                        }
                        std::collections::btree_map::Entry::Occupied(mut slot) => {
                            changed |= super::written_keyword::merge(slot.get_mut(), writes);
                        }
                    }
                }
            }
            if !changed {
                return Ok(program);
            }
        }
    }
}
