//! Resolve bindings in each clause against that clause's input sources.
use super::{BTreeMap, ExprKind, MatchCheck, Sources, Trace, TypedExpr, lookup};
use crate::analysis::CaseClause;

// Both the forward source trace and the backwards store proof visit
// the same tests. A known false test still runs, but its body cannot.
// A definite match cuts off every later clause.
#[cfg(feature = "independent")]
pub(super) fn conditions<'a>(
    shapes: &crate::shapes::Shapes,
    clauses: &'a [(TypedExpr, TypedExpr)],
) -> impl DoubleEndedIterator<Item = (&'a TypedExpr, Option<&'a TypedExpr>)> {
    let truth = move |test: &TypedExpr| {
        shapes
            .singleton_atom(test.ty)
            .map(|name| !matches!(name, "false" | "nil"))
    };
    let count = clauses
        .iter()
        .position(|(test, _)| truth(test) == Some(true))
        .map_or(clauses.len(), |index| index + 1);
    clauses[..count]
        .iter()
        .map(move |(test, body)| (test, (truth(test) != Some(false)).then_some(body)))
}

impl<'a> Trace<'a, '_> {
    // Tests can have effects, but only the result expressions can
    // provide a callback. Preserve tuple and field sources at the join.
    #[cfg(feature = "independent")]
    pub(super) fn trace_cond(
        &mut self,
        clauses: &'a [(TypedExpr, TypedExpr)],
        vars: &BTreeMap<u32, Sources>,
        subjects: &[Sources],
    ) -> Sources {
        let mut results = Sources::new();
        for (test, body) in conditions(self.shapes, clauses) {
            self.visit(test, vars, subjects);
            if let Some(body) = body {
                results.extend(self.visit(body, vars, subjects));
            }
        }
        results
    }

    pub(super) fn trace_case(
        &mut self,
        inputs: &'a [TypedExpr],
        module_subject: Option<usize>,
        clauses: &'a [CaseClause],
        vars: &BTreeMap<u32, Sources>,
        subjects: &[Sources],
    ) -> Sources {
        let values: Vec<_> = inputs
            .iter()
            .map(|input| self.visit(input, vars, subjects))
            .collect();
        if let Some(index) = module_subject {
            for origin in &values[index] {
                self.receivers
                    .entry((origin.clone(), (self.owner, inputs[index].id.as_str())))
                    .or_insert(&inputs[index].span);
            }
        }
        // An invocation binds its callee once. A subsequent field
        // projection reads a capture from that particular closure. Two
        // values with the same function type can enclose different maps.
        let outer_inputs = std::mem::take(&mut self.closure_inputs);
        for (index, input) in inputs.iter().enumerate() {
            if let Some(value) = self.literal(input) {
                let site = std::ptr::from_ref(value);
                if self.captures.contains_key(&site) {
                    self.closure_inputs.insert((index, None), site);
                } else if let Some(variants) =
                    super::super::variants::environments(self.shapes, value)
                {
                    for (member, closure) in variants.into_iter().enumerate() {
                        self.closure_inputs
                            .insert((index, Some(member)), std::ptr::from_ref(closure));
                    }
                }
            }
        }
        let mut returned = Sources::new();
        for clause in clauses {
            #[cfg(feature = "independent")]
            let message;
            #[cfg(feature = "independent")]
            let values = if matches!(inputs, [input] if matches!(input.kind, ExprKind::ActorMessage))
            {
                message = [self.incoming(&clause.checks)];
                message.as_slice()
            } else {
                values.as_slice()
            };
            #[cfg(not(feature = "independent"))]
            let values = values.as_slice();
            let outer = std::mem::take(&mut self.pattern_slots);
            #[cfg(feature = "independent")]
            let prefixes = std::mem::take(&mut self.prefixes);
            let mut shadowed = Vec::new();
            #[cfg(feature = "independent")]
            let mut aliases = Vec::new();
            let mut local = vars.clone();
            for check in &clause.checks {
                // Narrowing a nested subject starts a new projection path
                // at the slot. Save the origins at that point, before
                // later fields are selected from the narrowed value.
                if let MatchCheck::Variant { id, value, .. }
                | MatchCheck::Variants { id, value, .. }
                | MatchCheck::TupleFields { id, value, .. } = check
                {
                    let sources = self.visit(value, vars, values);
                    self.pattern_slots.insert(*id, sources);
                    continue;
                }
                #[cfg(feature = "independent")]
                if let MatchCheck::ListPrefix { id, len, value, .. }
                | MatchCheck::ListFields { id, len, value, .. } = check
                {
                    let roots = self.visit(value, vars, values);
                    self.prefixes.insert(*id, (*len, roots));
                    continue;
                }
                #[cfg(feature = "independent")]
                if let MatchCheck::ConsFields {
                    id, value, output, ..
                } = check
                {
                    // The pattern builds a synthetic tuple of heads followed
                    // by the remainder, which may itself be an atom.
                    use super::Source;
                    let roots = self.visit(value, vars, values);
                    let mut fields = Sources::new();
                    let last = output.len() - 1;
                    for (index, ty) in output.iter().enumerate() {
                        let sources = if index == last && !ty.is_atom() {
                            Source::tail(roots.clone(), index, self.paths)
                        } else {
                            Source::project_item(
                                &roots,
                                index,
                                Some(crate::analysis::ListEnd::First),
                                self.paths,
                            )
                        };
                        fields.extend(super::super::sources::pair(index, sources));
                    }
                    self.pattern_slots.insert(*id, fields);
                    continue;
                }
                if let MatchCheck::MapField { value, key, id, .. }
                | MatchCheck::MapFields { value, key, id, .. } = check
                {
                    let roots = self.visit(value, vars, values);
                    let keys = self.visit(key, vars, values);
                    self.pattern_slots
                        .insert(*id, lookup(&roots, &keys, self.paths));
                    continue;
                }
                for item in check.expressions() {
                    self.visit(item, vars, values);
                }
            }
            for (version, value) in &clause.bindings {
                let origins = self.visit(value, &local, values);
                local.insert(*version, origins);
                let assigned = match &value.kind {
                    ExprKind::CaseValue { subject, steps } if steps.is_empty() => &inputs[*subject],
                    _ => value,
                };
                #[cfg(feature = "independent")]
                {
                    let alias = if let ExprKind::Variable(v) = assigned.kind {
                        Some(*self.key_aliases.get(&v).unwrap_or(&v))
                    } else {
                        None
                    };
                    aliases.push((*version, self.key_aliases.remove(version)));
                    if let Some(key) = alias {
                        self.key_aliases.insert(*version, key);
                    }
                }
                #[cfg(feature = "independent")]
                self.fetched_binding(value, inputs);
                let literal = self.literal(assigned);
                let previous = self.literals.remove(version);
                if let Some(entries) = literal {
                    self.literals.insert(*version, entries);
                }
                shadowed.push((*version, previous));
            }
            for guard in &clause.guards {
                self.visit(guard, &local, values);
            }
            returned.extend(self.visit(&clause.body, &local, values));
            self.pattern_slots = outer;
            #[cfg(feature = "independent")]
            {
                self.prefixes = prefixes;
                for (version, previous) in aliases.into_iter().rev() {
                    self.key_aliases.remove(&version);
                    if let Some(key) = previous {
                        self.key_aliases.insert(version, key);
                    }
                }
            }
            for (version, previous) in shadowed.into_iter().rev() {
                self.literals.remove(&version);
                if let Some(entries) = previous {
                    self.literals.insert(version, entries);
                }
            }
        }
        self.closure_inputs = outer_inputs;
        returned
    }
}
