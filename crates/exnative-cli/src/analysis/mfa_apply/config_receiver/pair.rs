//! A configured callback such as {Handler, :translate} is a pair of
//! ordinary atoms. Remember the exact projection and classify a receiver
//! only when a reached call uses that binding in the module position.
use super::super::{Analyzer, Diagnostic, ExprKind, MatchCheck, MatchStep, TypedExpr};
use crate::analysis::EnvKey;

use std::collections::BTreeMap;

type Sources = BTreeMap<Option<String>, usize>;

impl Analyzer<'_> {
    fn pair_list(&self, expr: &TypedExpr) -> Option<usize> {
        match &expr.kind {
            ExprKind::EnvRead {
                cell,
                present,
                absent: None,
            } if matches!(present.kind, ExprKind::EnvValue) => {
                let ExprKind::List { items, tail: None } =
                    &self.env.cells[*cell].initial.as_ref()?.kind
                else {
                    return None;
                };
                items
                    .iter()
                    .any(|v| matches!(&v.kind, ExprKind::Tuple(pair) if pair.len() == 2))
                    .then_some(*cell)
            }
            ExprKind::Variable(version) => self
                .stack
                .last()?
                .read_parameters
                .pair_sources
                .get(version)?
                .get(&None)
                .copied(),
            _ => None,
        }
    }

    // Accept either a list or one level of literal map keys. Each unknown
    // key can replace any earlier entry, including a known callback list.
    pub(in crate::analysis) fn pair_sources(&self, value: &TypedExpr) -> Sources {
        let mut sources = Sources::new();
        match &value.kind {
            ExprKind::Variable(version) => {
                if let Some(frame) = self.stack.last()
                    && let Some(previous) = frame.read_parameters.pair_sources.get(version)
                {
                    return previous.clone();
                }
            }
            ExprKind::Map(entries) => {
                for (key, field) in entries {
                    let ExprKind::Atom(name) = &key.kind else {
                        sources.clear();
                        continue;
                    };
                    if let Some(cell) = self.pair_list(field) {
                        sources.insert(Some(name.clone()), cell);
                    } else if !sources.is_empty() {
                        sources.remove(&Some(name.clone()));
                    }
                }
            }
            _ => {
                if let Some(cell) = self.pair_list(value) {
                    sources.insert(None, cell);
                }
            }
        }
        sources
    }

    pub(in crate::analysis) fn with_pair_fields<'s, T>(
        &mut self,
        bindings: impl Iterator<Item = (u32, &'s [MatchStep])>,
        checks: &[MatchCheck],
        value: &TypedExpr,
        body: impl FnOnce(&mut Self) -> T,
    ) -> T {
        if self.env.cells.is_empty() {
            return body(self);
        }
        let sources = self.pair_sources(value);
        if sources.is_empty() {
            return body(self);
        }
        let Some(frame) = self.stack.last_mut() else {
            return body(self);
        };
        let params = &mut frame.read_parameters;
        let previous = params.clone();
        for (version, steps) in bindings {
            params.remove(version);
            match steps {
                [] => {
                    params.pair_sources.insert(version, sources.clone());
                }
                [
                    MatchStep::ListItem { index, prefix },
                    MatchStep::Field(column),
                ] => {
                    if let Some(cell) = prefix_cell(*prefix, checks, &sources) {
                        params.pair_fields.insert(version, (cell, *index, *column));
                    }
                }
                _ => (),
            }
        }
        let result = body(self);
        self.stack
            .last_mut()
            .expect("matching frame")
            .read_parameters = previous;
        result
    }

    fn configured_field(&self, operand: &TypedExpr) -> Option<(usize, (usize, usize), String)> {
        let ExprKind::Variable(version) = operand.kind else {
            return None;
        };
        let &(cell, row, column) = self
            .stack
            .last()?
            .read_parameters
            .pair_fields
            .get(&version)?;
        let entry = &self.env.cells[cell];
        let EnvKey::Application(app, _) = &entry.name else {
            return None;
        };
        // A later write can have the same Rust layout. Check the complete
        // preceding pass as well as the writes reached so far.
        if self.env_layouts.contains_key(&entry.name)
            || self.env.writes.contains_key(&entry.name)
            || self.env_deletions.contains(&entry.name)
            || self.env_lifecycle.contains(app)
        {
            return None;
        }
        #[cfg(feature = "independent")]
        if self.project.runtime_loader.is_some() && self.project.runtime_settings.as_ref().is_none_or(|writes| {
                writes.iter().any(|(a,k)| matches!(&entry.name, EnvKey::Application(app, key) if a == app && k == key))
            }) {
            return None;
        }
        let ExprKind::List { items, tail: None } = &entry.initial.as_ref()?.kind else {
            return None;
        };
        let ExprKind::Tuple(pair) = &items.get(row)?.kind else {
            return None;
        };
        if pair.len() != 2 {
            return None;
        }
        let ExprKind::Atom(atom) = &pair.get(column)?.kind else {
            return None;
        };
        Some((cell, (row, column), atom.clone()))
    }

    pub(in crate::analysis) fn callback_function(&self, operand: &TypedExpr) -> Option<String> {
        self.configured_field(operand).map(|(_, _, atom)| atom)
    }

    pub(in crate::analysis) fn callback_module(
        &mut self,
        operand: &TypedExpr,
    ) -> Result<Option<String>, Diagnostic> {
        let Some((cell, field, atom)) = self.configured_field(operand) else {
            return Ok(None);
        };
        let entry = &self.env.cells[cell];
        let EnvKey::Application(app, key) = &entry.name else {
            unreachable!()
        };
        if atom != "erlang"
            && !self
                .definitions
                .iter()
                .any(|(id, f)| f.module_atom.as_ref().unwrap_or(&id.module) == &atom)
        {
            return Err(self.reject(
                "EXN-CONFIG-MODULE",
                super::missing_module(app, key, &[], &atom),
                &operand.span,
            ));
        }
        self.env.cells[cell]
            .pair_receivers
            .insert(field, atom.clone());
        Ok(Some(atom))
    }
}

// Prefix slots are local to a pattern. The row number alone cannot
// distinguish the outer source list from an unrelated nested list.
fn prefix_cell(prefix: usize, checks: &[MatchCheck], sources: &Sources) -> Option<usize> {
    let steps = checks.iter().find_map(|check| match check {
        MatchCheck::ListPrefix { value, id, .. } if *id == prefix => root_path(value),
        _ => None,
    })?;
    match steps {
        [] => sources.get(&None).copied(),
        [MatchStep::MapValue(slot) | MatchStep::OwnedMapValue(slot)] => {
            checks.iter().find_map(|check| {
                let (MatchCheck::MapField { value, key, id, .. }
                | MatchCheck::MapFields { value, key, id, .. }) = check
                else {
                    return None;
                };
                if id != slot || !root_path(value)?.is_empty() {
                    return None;
                }
                let ExprKind::Atom(name) = &key.kind else {
                    return None;
                };
                sources.get(&Some(name.clone())).copied()
            })
        }
        _ => None,
    }
}

fn root_path(value: &TypedExpr) -> Option<&[MatchStep]> {
    match &value.kind {
        ExprKind::CaseValue { subject: 0, steps } => Some(steps),
        _ => None,
    }
}
