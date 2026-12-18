//! Supervisor accepts a module or {module, input}. Read static policy and
//! startup identity from the typed callback. Run that same callback in the
//! caller to obtain the actual argument, including any effects it performs.
use super::super::{Adapter, CaseClause, MatchFailure};
use super::{
    Analyzer, BTreeMap, ChildArguments, Diagnostic, ExprKind, FunctionId, SupervisorChild, Type,
    TypedExpr,
};
use super::{ChildRestart, ChildShutdown};

impl Analyzer<'_> {
    pub(super) fn module_child(&mut self, child: TypedExpr) -> Result<SupervisorChild, Diagnostic> {
        let span = &child.span;
        let make = |suffix: &str, (ty, kind)| TypedExpr {
            id: format!("{}.{}", child.id, suffix),
            span: span.clone(),
            ty,
            kind,
        };
        let invalid = || {
            Diagnostic::error(
                "EXN-SUPERVISOR",
                "expected a child specification map, module or {module, argument}",
            )
            .at(span)
        };
        let (module, input) = if let ExprKind::Tuple(pair) = child.kind {
            let Ok([module, input]) = <[_; 2]>::try_from(pair) else {
                return Err(self.with_path(invalid()));
            };
            (self.literal_module(&module), input)
        } else {
            (
                self.literal_module(&child),
                make(
                    "empty",
                    (
                        self.shapes.list(None),
                        ExprKind::List {
                            items: vec![],
                            tail: None,
                        },
                    ),
                ),
            )
        };
        let module = module.ok_or_else(|| self.with_path(invalid()))?;
        let callback = FunctionId::new(
            module.strip_prefix("Elixir.").unwrap_or(&module),
            "child_spec",
            1,
        );
        if !self
            .definitions
            .get(&callback)
            .is_some_and(|definition| definition.public)
        {
            return Err(self.reject(
                "EXN-SUPERVISOR",
                format!("child module requires a public {callback}"),
                span,
            ));
        }
        let (callback, ty) = self.visit(&callback, std::slice::from_ref(&input), span)?;
        let unsupported = || {
            self.reject(
                "EXN-SUPERVISOR",
                "child_spec/1 needs a static policy and a literal {module, function, args} start",
                span,
            )
        };
        let mut spec = BTreeMap::new();
        let body = &self.lowered.get(&callback).ok_or_else(unsupported)?.body;
        collect_fields(body, &mut spec).ok_or_else(unsupported)?;
        let Some(ExprKind::Tuple(mfa)) = spec.remove("start") else {
            return Err(unsupported());
        };
        let [module, function, args] = mfa.as_slice() else {
            return Err(unsupported());
        };
        let (
            ExprKind::Atom(module),
            ExprKind::Atom(function),
            ExprKind::List { items, tail: None },
        ) = (&module.kind, &function.kind, &args.kind)
        else {
            return Err(unsupported());
        };
        let positions: Vec<_> = items.iter().map(|item| item.ty).collect();
        let target = FunctionId::new(
            module.strip_prefix("Elixir.").unwrap_or(module),
            function,
            positions.len(),
        );
        let selected = spec
            .get("restart")
            .is_some_and(|kind| !matches!(kind, ExprKind::Atom(_)) && policy_choice(kind, true));
        if selected {
            spec.remove("restart");
        }
        let shutdown = spec.get("shutdown").is_some_and(|kind| {
            !matches!(kind, ExprKind::Atom(_) | ExprKind::Integer(_)) && policy_choice(kind, false)
        });
        if shutdown {
            spec.remove("shutdown");
        }
        let (id, mut policy) = self.child_policy(spec, span)?;
        if shutdown {
            policy.1 = ChildShutdown::FromSpec;
        }
        if selected {
            policy.0 = ChildRestart::FromSpec;
        }

        let bound = make("input", (input.ty, ExprKind::SupervisorArgument(0)));
        let call = make("spec", (ty, ExprKind::Call(callback, vec![bound])));
        let bound_spec = || {
            make(
                "child",
                (
                    ty,
                    ExprKind::CaseValue {
                        subject: 0,
                        steps: vec![],
                    },
                ),
            )
        };
        let start = make("mfa", self.dot_field(bound_spec(), "start", span)?);
        let index = make("position", (Type::Integer, ExprKind::Integer(2)));
        let args = make(
            "arguments",
            self.lower_adapter(Adapter::TupleElement, vec![start, index], span)?,
        );
        let mut fields = vec![];
        for (chosen, key) in [(selected, "restart"), (shutdown, "shutdown")] {
            if chosen {
                fields.push(make(key, self.dot_field(bound_spec(), key, span)?));
            }
        }
        let result = if fields.is_empty() {
            args
        } else {
            fields.push(args);
            let ty = self.shapes.tuple(fields.iter().map(|e| e.ty).collect());
            make("policy_and_arguments", (ty, ExprKind::Tuple(fields)))
        };
        let clause = CaseClause {
            checks: vec![],
            bindings: vec![],
            guards: vec![],
            body: result,
        };
        let args = make(
            "prepared",
            self.case_expression(vec![call], vec![clause], true, MatchFailure::Unreachable),
        );
        let arguments = ChildArguments::Callback {
            input: Box::new(input),
            list: Box::new(args),
            positions,
        };
        self.plan_child(id, policy, target, arguments, &child.id, span)
    }
}

// Read only the result, keeping the full callback for execution. Map.put
// overrides from use GenServer are applied in source order.
fn collect_fields<'a>(
    body: &'a TypedExpr,
    fields: &mut BTreeMap<&'a str, &'a ExprKind>,
) -> Option<()> {
    match &body.kind {
        ExprKind::Block(items) => collect_fields(items.last()?, fields)?,
        // A single function head can pattern match its argument. Only one
        // clause can return a specification, so its policy is unambiguous.
        ExprKind::Case { clauses, .. } if clauses.len() == 1 => {
            collect_fields(&clauses[0].body, fields)?;
        }
        ExprKind::Map(entries) => {
            for (key, value) in entries {
                let ExprKind::Atom(key) = &key.kind else {
                    return None;
                };
                fields.insert(key, &value.kind);
            }
        }
        ExprKind::MapPut {
            map, key, value, ..
        } => {
            collect_fields(map, fields)?;
            let ExprKind::Atom(key) = &key.kind else {
                return None;
            };
            fields.insert(key, &value.kind);
        }
        _ => return None,
    }
    Some(())
}

// Only admit a runtime choice when every branch returns a known policy.
// Conditions, guards and preceding effects still run in child_spec/1.
fn policy_choice(kind: &ExprKind, restart: bool) -> bool {
    match kind {
        ExprKind::Atom(name) if restart => {
            matches!(name.as_str(), "temporary" | "permanent" | "transient")
        }
        ExprKind::Atom(name) => matches!(name.as_str(), "brutal_kill" | "infinity"),
        ExprKind::Integer(ms) => !restart && u32::try_from(*ms).is_ok(),
        ExprKind::Case { clauses, .. } => {
            !clauses.is_empty() && clauses.iter().all(|c| policy_choice(&c.body.kind, restart))
        }
        ExprKind::Cond(clauses) => {
            !clauses.is_empty()
                && clauses
                    .iter()
                    .all(|(_, body)| policy_choice(&body.kind, restart))
        }
        ExprKind::Block(items) => items
            .last()
            .is_some_and(|item| policy_choice(&item.kind, restart)),
        _ => false,
    }
}
