//! Resolve bindings in each clause against that clause's input sources.
use super::{BTreeMap, ExprKind, MatchCheck, Sources, Trace, TypedExpr, lookup};
use crate::analysis::CaseClause;

impl<'a> Trace<'a, '_> {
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
            let outer = std::mem::take(&mut self.map_fields);
            #[cfg(feature = "independent")]
            let prefixes = std::mem::take(&mut self.prefixes);
            let mut shadowed = Vec::new();
            let mut local = vars.clone();
            let mut variants = BTreeMap::new();
            for check in &clause.checks {
                if let MatchCheck::Variant { id, value, .. } = check {
                    let sources = self.visit(value, vars, values);
                    variants.insert(*id, sources);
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
                if let MatchCheck::MapField { value, key, id, .. }
                | MatchCheck::MapFields { value, key, id, .. } = check
                {
                    let roots = self.visit(value, vars, values);
                    let keys = self.visit(key, vars, values);
                    self.map_fields
                        .insert(*id, lookup(&roots, &keys, self.paths));
                    continue;
                }
                for item in check.expressions() {
                    self.visit(item, vars, values);
                }
            }
            for (version, value) in &clause.bindings {
                // A guard on {:ok, mod} can rebind mod to a variant
                // slot whose input is the payload, not the whole pair.
                let origins = if let ExprKind::CaseValue { steps, .. } = &value.kind
                    && let [super::MatchStep::Variant(slot)] = steps.as_slice()
                    && let Some(sources) = variants.get(slot)
                {
                    sources.clone()
                } else {
                    self.visit(value, &local, values)
                };
                local.insert(*version, origins);
                let assigned = match &value.kind {
                    ExprKind::CaseValue { subject, steps } if steps.is_empty() => &inputs[*subject],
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
                self.visit(guard, &local, values);
            }
            returned.extend(self.visit(&clause.body, &local, values));
            self.map_fields = outer;
            #[cfg(feature = "independent")]
            {
                self.prefixes = prefixes;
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
