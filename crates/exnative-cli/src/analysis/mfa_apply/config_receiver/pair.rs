//! A configured callback such as {Handler, :translate} is a pair of
//! ordinary atoms. Remember the exact projection and classify a receiver
//! only when a reached call uses that binding in the module position.
use super::super::{Analyzer, Diagnostic, ExprKind, MatchCheck, MatchStep, TypedExpr};
use super::{ReceiverSource, compiled_module};
use crate::analysis::EnvKey;

use crate::analysis::app_env::{PairSource, PairSources as Sources, ReadParameters};
use std::collections::BTreeMap;

impl Analyzer<'_> {
    fn pair_list(&self, expr: &TypedExpr) -> Option<PairSource> {
        #[cfg(feature = "independent")]
        let expr = self.getter_read(expr);
        match &expr.kind {
            ExprKind::EnvRead {
                cell,
                present,
                absent: None,
            } if matches!(present.kind, ExprKind::EnvValue) => {
                let items = self.fixed_pairs(*cell)?;
                items
                    .iter()
                    .any(|v| matches!(&v.kind, ExprKind::Tuple(pair) if pair.len() == 2))
                    .then_some(PairSource {
                        cell: *cell,
                        offset: 0,
                        end: items.len(),
                    })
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

    // Use the source app and key here. Cell numbers are local to an
    // analysis pass and can change when a stored callback becomes reachable.
    pub(in crate::analysis) fn configured_map(
        &mut self,
        layout: super::super::Type,
        entries: &[(TypedExpr, TypedExpr)],
    ) -> super::super::Type {
        if self.env.cells.is_empty() {
            return layout;
        }
        let fields: Vec<_> = self
            .map_pair_sources(entries)
            .into_iter()
            .filter_map(|(name, source)| {
                let EnvKey::Application(app, key) = &self.env.cells[source.cell].name else {
                    return None;
                };
                Some(crate::shapes::ConfiguredField {
                    name: name?,
                    app: app.clone(),
                    key: key.clone(),
                    offset: source.offset,
                })
            })
            .collect();
        if fields.is_empty() {
            layout
        } else {
            self.shapes.retain_configured_fields(layout, fields.into())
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
            ExprKind::Map(entries) => return self.map_pair_sources(entries),
            _ => {
                if let Some(cell) = self.pair_list(value) {
                    sources.insert(None, cell);
                }
            }
        }
        if let Some(fields) = self.shapes.configured_fields(value.ty) {
            for field in fields {
                let key = EnvKey::Application(field.app.clone(), field.key.clone());
                if let Some(&cell) = self.env.index.get(&key)
                    && let Some(items) = self.fixed_pairs(cell)
                    && field.offset <= items.len()
                {
                    sources.insert(
                        Some(field.name.clone()),
                        PairSource {
                            cell,
                            offset: field.offset,
                            end: items.len(),
                        },
                    );
                }
            }
        }
        sources
    }

    fn map_pair_sources(&self, entries: &[(TypedExpr, TypedExpr)]) -> Sources {
        let mut sources = Sources::new();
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
        sources
    }

    pub(in crate::analysis) fn with_pair_fields<'s, T>(
        &mut self,
        bindings: impl Iterator<Item = (u32, usize, &'s [MatchStep])>,
        checks: &[MatchCheck],
        value: &TypedExpr,
        #[cfg(feature = "independent")] prior: Option<(&TypedExpr, &crate::wire::Expr)>,
        body: impl FnOnce(&mut Self) -> T,
    ) -> T {
        // Cells are allocated lazily. A list can be bound before the
        // very first write creates the corresponding cell.
        #[cfg(feature = "independent")]
        let keywords = self.keyword_fields(value);
        #[cfg(feature = "independent")]
        let snapshot = self.keyword_snapshot(value);
        #[cfg(feature = "independent")]
        let local = self.local_keyword_modules(value);
        #[cfg(feature = "independent")]
        let update = self.map_update(value);
        #[cfg(feature = "independent")]
        let callback = self.callback_input(value).or_else(|| {
            let (previous, rhs) = prior?;
            self.received_callback(previous, rhs, value)
        });
        #[cfg(feature = "independent")]
        let has_fields = callback.is_some()
            || keywords.is_some()
            || snapshot.is_some()
            || local.is_some()
            || update.is_some();
        #[cfg(not(feature = "independent"))]
        let has_fields = false;
        if self.env.cells.is_empty() && !has_fields {
            return body(self);
        }
        let sources = self.pair_sources(value);
        if sources.is_empty() && !has_fields {
            return body(self);
        }
        let Some(frame) = self.stack.last_mut() else {
            return body(self);
        };
        let params = &mut frame.read_parameters;
        let previous = params.clone();
        for (version, index, steps) in bindings {
            params.remove(version);
            #[cfg(feature = "independent")]
            if index == 0
                && let Some(input) = callback.as_ref().and_then(|v| v.binding(steps))
            {
                params.callback_inputs.insert(version, input);
            }
            #[cfg(feature = "independent")]
            if index == 0 && steps.is_empty() {
                if let Some(update) = update {
                    params.map_updates.insert(version, update);
                }
                if let Some(fields) = &keywords {
                    params.keyword_fields.insert(version, fields.clone());
                }
                if let Some(names) = &local {
                    params.local_modules.insert(version, names.clone());
                }
                if let Some(cell) = &snapshot {
                    params.keyword_snapshots.insert(version, cell.clone());
                }
            }
            if !sources.is_empty() {
                params.project_pairs(version, index, steps, checks, &sources);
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
        let items = self.fixed_pairs(cell)?;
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

    fn fixed_pairs(&self, cell: usize) -> Option<&[TypedExpr]> {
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
        Some(items)
    }

    pub(in crate::analysis) fn pair_subjects(
        &self,
        subjects: &[TypedExpr],
    ) -> BTreeMap<usize, Sources> {
        if self.env.cells.is_empty() {
            return BTreeMap::new();
        }
        subjects
            .iter()
            .enumerate()
            .filter_map(|(index, value)| {
                let sources = self.pair_sources(value);
                (!sources.is_empty()).then_some((index, sources))
            })
            .collect()
    }

    // Stop specializing a recursive consumer when the configured list
    // runs out. A mutable cell must never prune a clause using its seed.
    pub(in crate::analysis) fn mismatched_pair_subject(
        &self,
        subjects: &BTreeMap<usize, Sources>,
        checks: &[MatchCheck],
    ) -> Option<usize> {
        if subjects.is_empty() {
            return None;
        }
        for check in checks {
            let MatchCheck::ListPrefix {
                value, len, exact, ..
            } = check
            else {
                continue;
            };
            let ExprKind::CaseValue { subject, steps } = &value.kind else {
                continue;
            };
            if let Some(sources) = subjects.get(subject)
                && let Some(source) = list_source(*subject, steps, checks, sources)
                && let Some(items) = self.fixed_pairs(source.cell)
            {
                let left = items.len().saturating_sub(source.offset);
                if left < *len || (*exact && left != *len) {
                    return Some(*subject);
                }
            }
        }
        None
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
            && !compiled_module(self.project, &atom, self.definitions.values().copied())
        {
            return Err(self.reject(
                "EXN-CONFIG-MODULE",
                super::missing_module(app, key, &[], &atom),
                &operand.span,
            ));
        }
        self.env.cells[cell]
            .element_receivers
            .insert((field.0, Some(field.1)), atom.clone());
        Ok(Some(atom))
    }
}

impl ReadParameters {
    pub(in crate::analysis) fn project_pairs(
        &mut self,
        version: u32,
        subject: usize,
        steps: &[MatchStep],
        checks: &[MatchCheck],
        sources: &Sources,
    ) {
        match steps {
            [] => {
                self.pair_sources.insert(version, sources.clone());
            }
            [
                MatchStep::ListItem { index, prefix },
                MatchStep::Field(column),
            ] => {
                if let Some((source, _)) = prefix_cell(subject, *prefix, checks, sources) {
                    self.pair_fields
                        .insert(version, (source.cell, source.offset + index, *column));
                }
            }
            [MatchStep::ListTail { prefix }] => {
                if let Some((mut source, len)) = prefix_cell(subject, *prefix, checks, sources) {
                    // Assignment patterns can run outside a clause. Do not
                    // create an unbounded stream of new specialization keys
                    // when a pattern has already consumed the entire list.
                    if len > source.end - source.offset {
                        return;
                    }
                    source.offset += len;
                    self.pair_sources
                        .insert(version, Sources::from([(None, source)]));
                }
            }
            _ => {
                if let Some(source) = list_source(subject, steps, checks, sources) {
                    self.pair_sources
                        .insert(version, Sources::from([(None, source)]));
                }
            }
        }
    }
}

// Prefix slots are local to a pattern. The row number alone cannot
// distinguish the outer source list from an unrelated nested list.
fn prefix_cell(
    subject: usize,
    prefix: usize,
    checks: &[MatchCheck],
    sources: &Sources,
) -> Option<(PairSource, usize)> {
    checks.iter().find_map(|check| match check {
        MatchCheck::ListPrefix { value, id, len, .. } if *id == prefix => Some((
            list_source(subject, root_path(value, subject)?, checks, sources)?,
            *len,
        )),
        _ => None,
    })
}

fn list_source(
    subject: usize,
    steps: &[MatchStep],
    checks: &[MatchCheck],
    sources: &Sources,
) -> Option<PairSource> {
    match steps {
        [] => sources.get(&None).copied(),
        [MatchStep::MapValue(slot) | MatchStep::OwnedMapValue(slot)] => {
            checks.iter().find_map(|check| {
                let (MatchCheck::MapField { value, key, id, .. }
                | MatchCheck::MapFields { value, key, id, .. }) = check
                else {
                    return None;
                };
                if id != slot || !root_path(value, subject)?.is_empty() {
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

fn root_path(value: &TypedExpr, expected: usize) -> Option<&[MatchStep]> {
    match &value.kind {
        ExprKind::CaseValue { subject, steps } if *subject == expected => Some(steps),
        _ => None,
    }
}

impl Analyzer<'_> {
    // A heterogeneous keyword list has one element layout. Its selected
    // entry can be more precise, but only for an immutable configured list.
    pub(super) fn keyword_input<'b>(
        &'b self,
        expr: &'b TypedExpr,
    ) -> Option<(&'b TypedExpr, &'b String)> {
        let (list, key) = self.keyword_operands(expr)?;
        let key = match &key.kind {
            ExprKind::Atom(key) => key,
            _ => self
                .shapes
                .exact_atoms(key.ty)
                .filter(|names| names.len() == 1)?
                .first()?,
        };
        Some((list, key))
    }
    pub(super) fn keyword_operands<'b>(
        &self,
        expr: &'b TypedExpr,
    ) -> Option<(&'b TypedExpr, &'b TypedExpr)> {
        let (list, key) = match &expr.kind {
            ExprKind::KeywordGet { list, key, .. } => (&**list, &**key),
            ExprKind::Call(id, args)
                if self
                    .lowered
                    .get(id)
                    .is_some_and(|function| function.native_keyword_fetch)
                    || self
                        .definitions
                        .get(id)
                        .is_some_and(|function| function.native_keyword_fetch()) =>
            {
                let [list, key] = args.as_slice() else {
                    return None;
                };
                (list, key)
            }
            _ => return None,
        };
        Some((list, key))
    }
    // A computed fetch! can return only a first matching value. A
    // missing key raises. For get, a missing key would return the
    // fallback, so require every possible key to be present.
    #[cfg(feature = "independent")]
    pub(super) fn computed_keywords(
        &self,
        expr: &TypedExpr,
    ) -> Option<(usize, BTreeMap<String, String>)> {
        if self.target != crate::analysis::Target::Actor || self.keyword_input(expr).is_some() {
            return None;
        }
        let (list, key) = self.keyword_operands(expr)?;
        let keys = self
            .read_key_choices(key)
            .or_else(|| self.shapes.exact_atoms(key.ty).cloned());
        let source = self.pair_list(list)?;
        let mut entries = BTreeMap::new();
        for item in self
            .fixed_pairs(source.cell)?
            .get(source.offset..source.end)?
        {
            let ExprKind::Tuple(pair) = &item.kind else {
                return None;
            };
            let [k, v] = pair.as_slice() else { return None };
            let ExprKind::Atom(k) = &k.kind else {
                return None;
            };
            if entries.contains_key(k) || keys.as_ref().is_some_and(|set| !set.contains(k)) {
                continue;
            }
            let ExprKind::Atom(value) = &v.kind else {
                return None;
            };
            entries.insert(k.clone(), value.clone());
        }
        if matches!(expr.kind, ExprKind::KeywordGet { .. }) && entries.len() != keys?.len() {
            return None;
        }
        (!entries.is_empty()).then_some((source.cell, entries))
    }

    fn fixed_keyword(&self, expr: &TypedExpr) -> Option<(usize, String, String)> {
        let (list, key) = self.keyword_input(expr)?;
        let source = self.pair_list(list);
        #[cfg(feature = "independent")]
        let source = source.or_else(|| {
            let (cell, replaced) = self.keyword_snapshot(list)?;
            if replaced.is_empty() || replaced.contains(key) {
                return None;
            }
            Some(PairSource {
                cell,
                offset: 0,
                end: self.fixed_pairs(cell)?.len(),
            })
        });
        let source = source?;
        let entries = self.fixed_pairs(source.cell)?;
        for pair in entries.get(source.offset..source.end)? {
            let ExprKind::Tuple(fields) = &pair.kind else {
                return None;
            };
            let [name, value] = fields.as_slice() else {
                return None;
            };
            let ExprKind::Atom(name) = &name.kind else {
                return None;
            };
            if name == key {
                let ExprKind::Atom(atom) = &value.kind else {
                    return None;
                };
                return Some((source.cell, key.clone(), atom.clone()));
            }
        }
        None
    }

    pub(super) fn keyword_origin(&self, expr: &TypedExpr) -> Option<(usize, ReceiverSource)> {
        #[cfg(feature = "independent")]
        if let Some((cell, key)) = self.startup_keyword(expr) {
            return Some((cell, ReceiverSource::Startup { key, direct: true }));
        }
        #[cfg(feature = "independent")]
        if let Some((cell, key)) = self.written_keyword(expr) {
            return Some((cell, ReceiverSource::Written { key, direct: true }));
        }
        let (cell, key, atom) = self.fixed_keyword(expr)?;
        Some((
            cell,
            ReceiverSource::Fixed {
                key,
                atom,
                direct: true,
            },
        ))
    }

    pub(in crate::analysis) fn configured_keyword_type(
        &mut self,
        expr: &TypedExpr,
    ) -> Option<crate::analysis::Type> {
        if self.env.cells.is_empty() || !expr.ty.is_atom() {
            return None;
        }
        #[cfg(feature = "independent")]
        if let Some((cell, key)) = self.startup_keyword(expr) {
            return self.startup_keyword_type(cell, key);
        }
        #[cfg(feature = "independent")]
        if let Some((cell, key)) = self.written_keyword(expr) {
            return self.written_keyword_type(cell, &key);
        }
        #[cfg(feature = "independent")]
        if let Some(selection) = self
            .computed_written(expr)
            .or_else(|| self.computed_startup(expr))
        {
            self.env.cells[selection.cell].keyword_read = true;
            if selection.atoms.is_empty() {
                return Some(crate::analysis::Type::ATOM);
            }
            let members = selection
                .atoms
                .iter()
                .map(|v| self.shapes.atom(v))
                .collect::<Vec<_>>();
            return Some(self.shapes.union(members));
        }
        #[cfg(feature = "independent")]
        if let Some((_, fields)) = self.computed_keywords(expr) {
            let members = fields
                .values()
                .map(|v| self.shapes.atom(v))
                .collect::<Vec<_>>();
            return Some(self.shapes.union(members));
        }
        let (_, _, atom) = self.fixed_keyword(expr)?;
        Some(self.shapes.atom(&atom))
    }
}
