//! Follow configuration receivers across calls on the lowered graph.
//! A summary refers to parameter *positions*, not the union of all
//! arguments ever passed to a shared function. In particular, identity(x)
//! can feed a dispatch at one call site and ordinary data at another.
mod calls;
mod collect;
use super::compiled_module;
use super::paths::{Path, Paths};
use super::sources::{Source, Sources, field, insert, lookup, pair, via, without};
use crate::analysis::{
    EnvKey, ExprKind, ForCollection, ForDomain, FunctionId, LoweredFunction, MapPart,
    MapsOperation, MatchCheck, MatchStep, Program, Projection, TypedExpr,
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
    shapes: &'b crate::shapes::Shapes,
    map_fields: BTreeMap<usize, Sources>,
    // A literal right operand guarantees overwrites even when bound to a variable.
    literals: BTreeMap<u32, &'a TypedExpr>,
    // One trace borrows one immutable lowered body. Match an expression
    // by identity even when synthetic expressions share its source id.
    entries: BTreeMap<*const TypedExpr, Vec<(Sources, Sources)>>,
    captures: BTreeMap<*const TypedExpr, Vec<Sources>>,
    paths: &'b Paths,
    known: &'b BTreeMap<FunctionId, Summary<'a>>,
    functions: &'a BTreeMap<FunctionId, LoweredFunction>,
    receivers: BTreeMap<Source, &'a Span>,
}

impl<'a> Trace<'a, '_> {
    fn literal(&self, expr: &'a TypedExpr) -> Option<&'a TypedExpr> {
        match &expr.kind {
            ExprKind::Map(_) | ExprKind::List { .. } => Some(expr),
            ExprKind::Variable(version) => self.literals.get(version).copied(),
            ExprKind::Tuple(_) if self.captures.contains_key(&std::ptr::from_ref(expr)) => {
                Some(expr)
            }
            _ => None,
        }
    }

    fn visit(
        &mut self,
        expr: &'a TypedExpr,
        vars: &BTreeMap<u32, Sources>,
        subjects: &[Sources],
    ) -> Sources {
        match &expr.kind {
            ExprKind::Atom(atom) => Sources::from([Source::Literal(atom.clone())]),
            ExprKind::Tuple(fields)
                if matches!(
                    self.shapes.get(expr.ty),
                    Some(crate::shapes::Shape::Closure { .. })
                ) =>
            {
                let captures = fields
                    .iter()
                    .map(|v| self.visit(v, vars, subjects))
                    .collect();
                self.captures.insert(std::ptr::from_ref(expr), captures);
                Sources::from([Source::Unknown])
            }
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
                        MatchStep::Field(i @ (0 | 1)) => projected = field(*i, &projected),
                        MatchStep::MapValue(id) | MatchStep::OwnedMapValue(id) => {
                            projected = self.map_fields.get(id).cloned().unwrap_or_default();
                        }
                        _ => return Sources::from([Source::Unknown]),
                    }
                }
                projected
            }
            ExprKind::Project {
                value,
                projection:
                    Projection::TupleElement(i @ (0 | 1))
                    | Projection::ActorTupleElement {
                        index: i @ (0 | 1), ..
                    },
            } => field(*i, &self.visit(value, vars, subjects)),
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
                Sources::from([Source::Cell(*cell, None, Vec::new())])
            }
            ExprKind::Maps {
                operation: MapsOperation::List(MapPart::Entries),
                operands,
                ..
            } => self.visit(&operands[0], vars, subjects),
            ExprKind::Maps {
                operation: MapsOperation::Take,
                operands,
                ..
            } => {
                let keys = self.visit(&operands[0], vars, subjects);
                let roots = self.visit(&operands[1], vars, subjects);
                let mut result = pair(0, lookup(&roots, &keys, self.paths));
                result.extend(pair(1, without(roots, &keys)));
                result
            }
            ExprKind::Tuple(fields) if fields.len() == 2 => {
                let mut result = pair(0, self.visit(&fields[0], vars, subjects));
                result.extend(pair(1, self.visit(&fields[1], vars, subjects)));
                result
            }
            ExprKind::ForCollect {
                collection: ForCollection::Map { .. },
                seed,
                body,
                ..
            } if let ExprKind::ForLoop {
                source,
                domain: ForDomain::List(_) | ForDomain::Map,
                body,
            } = &body.kind =>
            {
                let seed = seed
                    .as_deref()
                    .map(|v| self.visit(v, vars, subjects))
                    .unwrap_or_default();
                let incoming = self.visit(source, vars, subjects);
                self.visit(body, vars, subjects);
                self.collected(
                    source,
                    collect::projection(body, None),
                    incoming,
                    seed,
                    expr.ty.canonical_key(),
                )
            }
            ExprKind::List { items, tail } => {
                let mut roots = tail
                    .as_ref()
                    .map(|t| self.visit(t, vars, subjects))
                    .unwrap_or_default();
                let mut entries = Vec::new();
                for item in items {
                    if let ExprKind::Tuple(pair) = &item.kind
                        && let [key, value] = pair.as_slice()
                    {
                        let keys = self.visit(key, vars, subjects);
                        let fields = self.visit(value, vars, subjects);
                        entries.push((keys, fields));
                    } else {
                        self.visit(item, vars, subjects);
                    }
                }
                // A keyword lookup chooses the first match. A map
                // collector consumes the very same list in forward order.
                for (keys, fields) in entries.iter().rev() {
                    roots = insert(roots, keys, fields.clone(), expr.ty.canonical_key());
                }
                if tail.is_none() && entries.len() == items.len() && !entries.is_empty() {
                    self.entries.insert(std::ptr::from_ref(expr), entries);
                }
                roots
            }
            ExprKind::Map(entries) => {
                let mut roots = Sources::new();
                let mut fields_written = Vec::new();
                for (key, value) in entries {
                    let keys = self.visit(key, vars, subjects);
                    let fields = self.visit(value, vars, subjects);
                    if self
                        .shapes
                        .alternatives(&key.ty)
                        .iter()
                        .any(|k| k.is_atom())
                    {
                        roots = insert(roots, &keys, fields.clone(), expr.ty.canonical_key());
                        fields_written.push((keys, fields));
                    }
                }
                self.entries
                    .insert(std::ptr::from_ref(expr), fields_written);
                roots
            }
            ExprKind::MapPut {
                map, key, value, ..
            } => {
                let roots = self.visit(map, vars, subjects);
                let keys = self.visit(key, vars, subjects);
                let fields = self.visit(value, vars, subjects);
                if self
                    .shapes
                    .alternatives(&key.ty)
                    .iter()
                    .any(|k| k.is_atom())
                {
                    insert(roots, &keys, fields, expr.ty.canonical_key())
                } else {
                    roots
                }
            }
            ExprKind::Maps {
                operation: MapsOperation::Merge,
                operands,
                ..
            } => {
                let seed = self.visit(&operands[0], vars, subjects);
                let incoming = self.visit(&operands[1], vars, subjects);
                self.overlay(&operands[1], incoming, seed, expr.ty.canonical_key())
            }
            ExprKind::MapFetch { map, key, .. } => {
                let roots = self.visit(map, vars, subjects);
                let keys = self.visit(key, vars, subjects);
                pair(1, lookup(&roots, &keys, self.paths))
            }
            ExprKind::Maps {
                operation: MapsOperation::Remove,
                operands,
                ..
            } => {
                let keys = self.visit(&operands[0], vars, subjects);
                let roots = self.visit(&operands[1], vars, subjects);
                without(roots, &keys)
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
                    let outer = std::mem::take(&mut self.map_fields);
                    let mut shadowed = Vec::new();
                    let mut local = vars.clone();
                    for check in &clause.checks {
                        if let MatchCheck::MapField { value, key, id, .. }
                        | MatchCheck::MapFields { value, key, id, .. } = check
                        {
                            let roots = self.visit(value, vars, &values);
                            let keys = self.visit(key, vars, &values);
                            self.map_fields
                                .insert(*id, lookup(&roots, &keys, self.paths));
                            continue;
                        }
                        for item in check.expressions() {
                            self.visit(item, vars, &values);
                        }
                    }
                    for (version, value) in &clause.bindings {
                        let origins = self.visit(value, &local, &values);
                        local.insert(*version, origins);
                        let assigned = match &value.kind {
                            ExprKind::CaseValue { subject, steps } if steps.is_empty() => {
                                &inputs[*subject]
                            }
                            _ => value,
                        };
                        let literal = self.literal(assigned);
                        let previous = self.literals.remove(version);
                        if let Some(entries) = literal {
                            self.literals.insert(*version, entries);
                        }
                        shadowed.push((*version, previous));
                    }
                    for guard in &clause.guards {
                        self.visit(guard, &local, &values);
                    }
                    returned.extend(self.visit(&clause.body, &local, &values));
                    self.map_fields = outer;
                    for (version, previous) in shadowed.into_iter().rev() {
                        self.literals.remove(&version);
                        if let Some(entries) = previous {
                            self.literals.insert(version, entries);
                        }
                    }
                }
                returned
            }
            ExprKind::Call(id, inputs) => {
                let mut args: Vec<_> = inputs
                    .iter()
                    .map(|arg| self.visit(arg, vars, subjects))
                    .collect();
                if self.functions.get(id).is_some_and(|f| f.native_map_into)
                    && let [_, _, transform] = inputs.as_slice()
                    && let Some(closure) = self.literal(transform)
                    && let Some(captures) = self.captures.get(&std::ptr::from_ref(closure))
                {
                    args.extend_from_slice(captures);
                }
                self.call(id, inputs, &args, expr.ty.canonical_key())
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
    shapes: &crate::shapes::Shapes,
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
                shapes,
                map_fields: BTreeMap::new(),
                literals: BTreeMap::new(),
                entries: BTreeMap::new(),
                captures: BTreeMap::new(),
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
        #[cfg(feature = "independent")]
        let paths = paths.with_application_writes(&self.application_env, &self.shapes);
        for ((index, path), span) in receivers(&self.shapes, &self.functions, &paths) {
            let cell = &mut self.application_env[index];
            let EnvKey::Application(app, key) = &cell.name else {
                continue;
            };
            // Standalone files have no Mix configuration; their default
            // :elixir/:time_zone_database setting still tests runtime
            // UndefinedFunctionError on uncompiled providers.
            #[cfg(feature = "independent")]
            if project.standalone && app == "elixir" && key == "time_zone_database" {
                continue;
            }
            let Some(atoms) = paths.atoms(index, path) else {
                continue;
            };
            let keys = paths.keys(path);
            if atoms.is_empty() {
                return Err(Diagnostic::error(
                    "EXN-CONFIG-MODULE",
                    super::unbounded(app, key, keys, paths.unbounded_source(index, path)),
                )
                .at(span));
            }
            if keys.len() == 1
                && let Some(row) = paths.duplicate(index, path)
            {
                cell.keyword_receivers
                    .entry(keys[0].clone())
                    .or_default()
                    .insert(row);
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
