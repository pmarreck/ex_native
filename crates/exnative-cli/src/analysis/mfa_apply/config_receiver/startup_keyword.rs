//! A known keyword entry survives Config's recursive merge. Never
//! specialize a mutable application setting to its startup value.
use super::paths::Path;
use crate::analysis::{Analyzer, EnvKey, ExprKind, FunctionId, Program, Target, Type, TypedExpr};
use crate::diagnostic::Diagnostic;
use crate::wire::{Function, Project};

impl Analyzer<'_> {
    pub(super) fn startup_keyword(&self, expr: &TypedExpr) -> Option<(usize, String, String)> {
        if self.project.runtime_loader.is_none() || self.in_loader() {
            return None;
        }
        let (list, key) = self.keyword_input(expr)?;
        let ExprKind::EnvRead {
            cell,
            present,
            absent: None,
        } = &list.kind
        else {
            return None;
        };
        if !matches!(present.kind, ExprKind::EnvValue) {
            return None;
        }
        let entry = &self.env.cells[*cell];
        let EnvKey::Application(app, setting) = &entry.name else {
            return None;
        };
        if self
            .project
            .mutable_settings
            .as_ref()?
            .contains(&(app.clone(), setting.clone()))
            || !self.project.runtime_writes.iter().any(
                |w| matches!(w.path.as_slice(),[a,k,field] if a==app && k==setting && field==key),
            )
        {
            return None;
        }
        // Requiring a literal initial atom also rules out the default
        // argument of Keyword.get when an optional write does not run.
        let ExprKind::List { items, tail: None } = &entry.initial.as_ref()?.kind else {
            return None;
        };
        for item in items {
            let ExprKind::Tuple(pair) = &item.kind else {
                return None;
            };
            let [k, v] = pair.as_slice() else { return None };
            if matches!(&k.kind,ExprKind::Atom(name) if name==key) {
                let ExprKind::Atom(atom) = &v.kind else {
                    return None;
                };
                return Some((*cell, key.clone(), atom.clone()));
            }
        }
        None
    }

    pub(super) fn startup_keyword_type(&mut self, cell: usize, key: String) -> Option<Type> {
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
    // Each additional pass excludes at least one more configured key.
    pub(crate) fn analyze_configured(
        &mut self,
        definitions: &[Function],
        entry: FunctionId,
        target: Target,
    ) -> Result<Program, Diagnostic> {
        self.mutable_settings = Some(Default::default());
        loop {
            let program = crate::analysis::analyze(definitions, self, entry.clone(), target)?;
            if !self
                .runtime_writes
                .iter()
                .any(|write| write.path.len() == 3)
            {
                return Ok(program);
            }
            let excluded = self.mutable_settings.as_mut().expect("configured analysis");
            let count = excluded.len();
            for cell in &program.application_env {
                if cell.written_by_application
                    && let EnvKey::Application(app, key) = &cell.name
                    && self
                        .runtime_writes
                        .iter()
                        .any(|w| matches!(w.path.as_slice(),[a,k,_] if a==app && k==key))
                {
                    excluded.insert((app.clone(), key.clone()));
                }
            }
            if excluded.len() == count {
                return Ok(program);
            }
        }
    }
}
