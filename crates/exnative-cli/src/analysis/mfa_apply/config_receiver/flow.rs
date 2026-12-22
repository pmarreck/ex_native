//! Follow configuration receivers across calls on the lowered graph.
//! A summary refers to parameter *positions*, not the union of all
//! arguments ever passed to a shared function. In particular, identity(x)
//! can feed a dispatch at one call site and ordinary data at another.
use super::compiled_module;
use super::paths::{Path, Paths};
use super::sources::{Source, Sources, lookup, payload, via};
use crate::analysis::{
    EnvKey, ExprKind, FunctionId, LoweredFunction, MatchStep, Program, Projection, TypedExpr,
};
use crate::diagnostic::{Diagnostic, Span};
use crate::wire::{Function, Project};
use std::collections::BTreeMap;

#[derive(Default)]
struct Summary<'a> {
    returned: Sources,
    receivers: BTreeMap<Source, &'a Span>,
}

struct Trace<'a, 'b> {
    paths: &'b Paths,
    known: &'b BTreeMap<FunctionId, Summary<'a>>,
    functions: &'a BTreeMap<FunctionId, LoweredFunction>,
    receivers: BTreeMap<Source, &'a Span>,
}

impl<'a> Trace<'a, '_> {
    fn visit(
        &mut self,
        expr: &'a TypedExpr,
        vars: &BTreeMap<u32, Sources>,
        subjects: &[Sources],
    ) -> Sources {
        match &expr.kind {
            ExprKind::Atom(atom) => Sources::from([Source::Literal(atom.clone())]),
            ExprKind::Tuple(fields)
                if fields.len() == 3 && expr.first_tuple_atom() == Some("via") =>
            {
                let providers = self.visit(&fields[1], vars, subjects);
                self.visit(&fields[2], vars, subjects);
                via(providers)
            }
            ExprKind::Variable(v) => vars
                .get(v)
                .cloned()
                .unwrap_or_else(|| Sources::from([Source::Unknown])),
            ExprKind::CaseValue { subject, steps } => {
                let Some(values) = subjects.get(*subject) else {
                    return Sources::from([Source::Unknown]);
                };
                // Variant tests choose a representation. Only a field
                // projection removes the success tuple around the value.
                let mut projected = values.clone();
                for step in steps {
                    match step {
                        MatchStep::Variant(_)
                        | MatchStep::Variants(_)
                        | MatchStep::TupleFields(_) => (),
                        MatchStep::Field(1) => projected = payload(&projected),
                        _ => return Sources::from([Source::Unknown]),
                    }
                }
                projected
            }
            ExprKind::Project {
                value,
                projection:
                    Projection::TupleElement(1) | Projection::ActorTupleElement { index: 1, .. },
            } => payload(&self.visit(value, vars, subjects)),
            // get_all_env/1 appends one optional [{key, value}] per
            // setting. Retain each key until a keyword lookup selects it.
            ExprKind::ListAppend(entry, rest) => {
                self.visit(entry, vars, subjects);
                let mut entries = self.visit(rest, vars, subjects);
                if let ExprKind::EnvRead { cell, present, .. } = &entry.kind
                    && let ExprKind::List { items, tail: None } = &present.kind
                    && let [pair] = items.as_slice()
                    && let ExprKind::Tuple(fields) = &pair.kind
                    && let [key, value] = fields.as_slice()
                    && let ExprKind::Atom(name) = &key.kind
                    && matches!(value.kind, ExprKind::EnvValue)
                {
                    entries.insert(Source::Entry(*cell, name.clone(), Vec::new()));
                    entries
                } else {
                    Sources::from([Source::Unknown])
                }
            }
            ExprKind::EnvRead { cell, present, .. }
                if matches!(&present.kind, ExprKind::Tuple(items)
                    if matches!(items.as_slice(), [tag, value]
                        if matches!(&tag.kind, ExprKind::Atom(name) if name == "ok")
                            && matches!(value.kind, ExprKind::EnvValue))) =>
            {
                for child in expr.children() {
                    self.visit(child, vars, subjects);
                }
                Sources::from([Source::Fetched(*cell)])
            }
            ExprKind::EnvRead { cell, present, .. }
                if matches!(present.kind, ExprKind::EnvValue) =>
            {
                for child in expr.children() {
                    self.visit(child, vars, subjects);
                }
                Sources::from([Source::Cell(*cell, Vec::new())])
            }
            ExprKind::KeywordGet {
                list: input,
                key,
                default,
                ..
            }
            | ExprKind::MapGet {
                map: input,
                key,
                default,
                ..
            } => {
                let roots = self.visit(input, vars, subjects);
                let keys = self.visit(key, vars, subjects);
                let mut values = default
                    .as_deref()
                    .map(|e| self.visit(e, vars, subjects))
                    .unwrap_or_default();
                values.extend(lookup(&roots, &keys, self.paths));
                values
            }
            ExprKind::MapField { value, name, .. } => lookup(
                &self.visit(value, vars, subjects),
                &Sources::from([Source::Literal(name.clone())]),
                self.paths,
            ),
            ExprKind::MapGetRequired { map, key, .. } => {
                let roots = self.visit(map, vars, subjects);
                let keys = self.visit(key, vars, subjects);
                lookup(&roots, &keys, self.paths)
            }
            ExprKind::Block(items) => {
                let mut last = Sources::new();
                for item in items {
                    last = self.visit(item, vars, subjects)
                }
                last
            }
            ExprKind::Case {
                subjects: inputs,
                module_subject,
                clauses,
                ..
            } => {
                let values: Vec<_> = inputs
                    .iter()
                    .map(|input| self.visit(input, vars, subjects))
                    .collect();
                if let Some(index) = module_subject {
                    for origin in &values[*index] {
                        self.receivers
                            .entry(origin.clone())
                            .or_insert(&inputs[*index].span);
                    }
                }
                let mut returned = Sources::new();
                for clause in clauses {
                    let mut local = vars.clone();
                    for check in &clause.checks {
                        for item in check.expressions() {
                            self.visit(item, vars, &values);
                        }
                    }
                    for (version, value) in &clause.bindings {
                        let origins = self.visit(value, &local, &values);
                        local.insert(*version, origins);
                    }
                    for guard in &clause.guards {
                        self.visit(guard, &local, &values);
                    }
                    returned.extend(self.visit(&clause.body, &local, &values));
                }
                returned
            }
            ExprKind::Call(id, inputs) => {
                let args: Vec<_> = inputs
                    .iter()
                    .map(|arg| self.visit(arg, vars, subjects))
                    .collect();
                // The native fetch! helper returns the selected field or raises.
                // Its recursive list walk obscures the projection in its body.
                if let [roots, keys] = args.as_slice()
                    && self
                        .functions
                        .get(id)
                        .is_some_and(|f| f.native_keyword_fetch)
                {
                    return lookup(roots, keys, self.paths);
                }
                let Some(callee) = self.known.get(id) else {
                    return Sources::new();
                };
                for (source, &span) in &callee.receivers {
                    for origin in source.resolve(&args, self.paths) {
                        self.receivers.entry(origin).or_insert(span);
                    }
                }
                callee
                    .returned
                    .iter()
                    .flat_map(|s| s.resolve(&args, self.paths))
                    .collect()
            }
            _ => {
                // Descendants may contain a dispatch. A comparison or a
                // container does not itself forward an atom to its caller.
                for child in expr.children() {
                    self.visit(child, vars, subjects);
                }
                Sources::from([Source::Unknown])
            }
        }
    }
}

fn receivers<'a>(
    functions: &'a BTreeMap<FunctionId, LoweredFunction>,
    paths: &Paths,
) -> BTreeMap<(usize, Path), &'a Span> {
    let mut known = BTreeMap::new();
    // Add facts monotonically. Each function has finitely many parameter
    // positions and environment cells, including in a recursive cycle.
    loop {
        let mut changed = false;
        for (id, function) in functions {
            let vars = function
                .params
                .iter()
                .enumerate()
                .map(|(index, (version, _))| {
                    (
                        *version,
                        Sources::from([Source::Parameter(index, Vec::new())]),
                    )
                })
                .collect();
            let mut trace = Trace {
                paths,
                known: &known,
                functions,
                receivers: BTreeMap::new(),
            };
            let returned = trace.visit(&function.body, &vars, &[]);
            let receivers = trace.receivers;
            let summary = known.entry(id.clone()).or_default();
            let size = summary.returned.len() + summary.receivers.len();
            summary.returned.extend(returned);
            for (origin, span) in receivers {
                summary.receivers.entry(origin).or_insert(span);
            }
            changed |= size != summary.returned.len() + summary.receivers.len();
        }
        if !changed {
            break;
        }
    }
    known
        .into_values()
        .flat_map(|summary| summary.receivers)
        .flat_map(|(origin, span)| {
            origin
                .receivers(paths)
                .into_iter()
                .map(move |key| (key, span))
        })
        .collect()
}

impl Program {
    pub(crate) fn verify_configuration_receivers(
        &mut self,
        project: &Project,
        definitions: &[Function],
    ) -> Result<(), Diagnostic> {
        if !self
            .application_env
            .iter()
            .any(|cell| matches!(cell.name, EnvKey::Application(..)))
        {
            return Ok(());
        }
        let paths = Paths::from_cells(&self.application_env);
        #[cfg(feature = "independent")]
        let paths = paths.hydrate(&self.application_env, project.runtime_writes.iter());
        for ((index, path), span) in receivers(&self.functions, &paths) {
            let cell = &mut self.application_env[index];
            let EnvKey::Application(app, key) = &cell.name else {
                continue;
            };
            let Some(atoms) = paths.atoms(index, path) else {
                continue;
            };
            let keys = paths.keys(path);
            if atoms.is_empty() {
                return Err(Diagnostic::error(
                    "EXN-CONFIG-MODULE",
                    super::unbounded(app, key, keys),
                )
                .at(span));
            }
            for atom in atoms {
                if !cell
                    .module_receivers
                    .entry(keys.to_vec())
                    .or_default()
                    .insert(atom.clone())
                {
                    continue;
                }

                if atom == "erlang" || compiled_module(project, atom, definitions.iter()) {
                    continue;
                }
                return Err(Diagnostic::error(
                    "EXN-CONFIG-MODULE",
                    super::missing_module(app, key, keys, atom),
                )
                .at(span));
            }
        }
        Ok(())
    }
}
