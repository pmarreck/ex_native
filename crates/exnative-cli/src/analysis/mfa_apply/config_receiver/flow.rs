//! Follow configuration receivers across calls on the lowered graph.
//! A summary refers to parameter *positions*, not the union of all
//! arguments ever passed to a shared function. In particular, identity(x)
//! can feed a dispatch at one call site and ordinary data at another.
use super::paths::{Path, Paths};
use crate::analysis::{EnvKey, ExprKind, FunctionId, LoweredFunction, Program, TypedExpr};
use crate::diagnostic::{Diagnostic, Span};
use crate::wire::Function;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Source {
    Parameter(usize, Path),
    Cell(usize, Path),
}

type Sources = BTreeSet<Source>;

#[derive(Default)]
struct Summary<'a> {
    returned: Sources,
    receivers: BTreeMap<Source, &'a Span>,
}

impl Source {
    fn project(self, keys: &[String], paths: &Paths) -> Option<Self> {
        Some(match self {
            Self::Cell(index, path) => Self::Cell(index, paths.append(path, keys)?),
            Self::Parameter(index, path) => Self::Parameter(index, paths.append(path, keys)?),
        })
    }
}
fn resolve(source: Source, args: &[Sources], paths: &Paths) -> Sources {
    match source {
        Source::Cell(..) => Sources::from([source]),
        Source::Parameter(index, path) => args
            .get(index)
            .into_iter()
            .flatten()
            .filter_map(|source| {
                let mut selected = source.project(paths.keys(path), paths)?;
                let (Source::Cell(_, key) | Source::Parameter(_, key)) = &mut selected;
                key.further |= path.further;
                Some(selected)
            })
            .collect(),
    }
}

struct Trace<'a, 'b> {
    paths: &'b Paths,
    known: &'b BTreeMap<FunctionId, Summary<'a>>,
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
            ExprKind::Variable(v) => vars.get(v).cloned().unwrap_or_default(),
            ExprKind::CaseValue { subject, steps } if steps.is_empty() => {
                subjects.get(*subject).cloned().unwrap_or_default()
            }
            ExprKind::EnvRead { cell, present, .. }
                if matches!(present.kind, ExprKind::EnvValue) =>
            {
                for child in expr.children() {
                    self.visit(child, vars, subjects);
                }
                Sources::from([Source::Cell(*cell, Path::default())])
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
                self.visit(key, vars, subjects);
                let mut values = default
                    .as_deref()
                    .map(|e| self.visit(e, vars, subjects))
                    .unwrap_or_default();
                if let ExprKind::Atom(name) = &key.kind {
                    values.extend(
                        roots
                            .iter()
                            .filter_map(|s| s.project(std::slice::from_ref(name), self.paths)),
                    );
                }
                values
            }
            ExprKind::MapField { value, name, .. } => self
                .visit(value, vars, subjects)
                .iter()
                .filter_map(|s| s.project(std::slice::from_ref(name), self.paths))
                .collect(),
            ExprKind::MapGetRequired { map, key, .. } => {
                let roots = self.visit(map, vars, subjects);
                self.visit(key, vars, subjects);
                if let ExprKind::Atom(name) = &key.kind {
                    roots
                        .iter()
                        .filter_map(|s| s.project(std::slice::from_ref(name), self.paths))
                        .collect()
                } else {
                    Sources::new()
                }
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
                clauses,
                ..
            } => {
                let values: Vec<_> = inputs
                    .iter()
                    .map(|input| self.visit(input, vars, subjects))
                    .collect();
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
                let Some(callee) = self.known.get(id) else {
                    return Sources::new();
                };
                for (&source, &span) in &callee.receivers {
                    for origin in resolve(source, &args, self.paths) {
                        self.receivers.entry(origin).or_insert(span);
                    }
                }
                callee
                    .returned
                    .iter()
                    .flat_map(|s| resolve(*s, &args, self.paths))
                    .collect()
            }
            // Runtime dispatch always ends with this branch. Its module
            // projects the operand already evaluated by the enclosing case.
            ExprKind::UndefinedExternalCall { module, .. } => {
                for origin in self.visit(module, vars, subjects) {
                    self.receivers.entry(origin).or_insert(&expr.span);
                }
                Sources::new()
            }
            _ => {
                // Descendants may contain a dispatch. A comparison or a
                // container does not itself forward an atom to its caller.
                for child in expr.children() {
                    self.visit(child, vars, subjects);
                }
                Sources::new()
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
                        Sources::from([Source::Parameter(index, Path::default())]),
                    )
                })
                .collect();
            let mut trace = Trace {
                paths,
                known: &known,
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
        .filter_map(|(origin, span)| match origin {
            Source::Cell(index, path) => Some(((index, path), span)),
            Source::Parameter(..) => None,
        })
        .collect()
}

impl Program {
    pub(crate) fn verify_configuration_receivers(
        &mut self,
        definitions: &[Function],
        #[cfg(feature = "independent")] files: &[crate::direct::References],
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
        let paths = paths.hydrate(
            &self.application_env,
            files.iter().flat_map(|file| &file.boot),
        );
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

                if atom == "erlang"
                    || definitions
                        .iter()
                        .any(|f| f.module_atom.as_ref().unwrap_or(&f.module) == atom)
                {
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
