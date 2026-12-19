//! Supervisor accepts a module or {module, input}. Read static policy and
//! startup identity from the typed callback. Run that same callback in the
//! caller to obtain the actual argument, including any effects it performs.
use super::super::{Adapter, CaseClause, MatchFailure};
use super::{
    Analyzer, BTreeMap, ChildArguments, Diagnostic, ExprKind, FunctionId, SupervisorChild, Type,
    TypedExpr,
};
use super::{ChildRestart, ChildShutdown};

// Check the original module atom before converting it to a backend
// function ID. Two atoms that lower to the same spelling may be distinct.
struct Branch {
    id: String,
    module: String,
    #[cfg(feature = "independent")]
    site: crate::diagnostic::Span,
    function: String,
    positions: Vec<Type>,
    restart: ChildRestart,
    shutdown: ChildShutdown,
    has_restart: bool,
    has_shutdown: bool,
}

impl Analyzer<'_> {
    fn child_branch(
        &self,
        mut spec: Fields<'_>,
        span: &crate::diagnostic::Span,
    ) -> Result<Branch, Diagnostic> {
        let unsupported = || {
            self.reject(
                "EXN-SUPERVISOR",
                "child_spec/1 needs a literal {module, function, args} start",
                span,
            )
        };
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
        let restart_key = spec.contains_key("restart");
        let shutdown_key = spec.contains_key("shutdown");
        let selected = spec.get("restart").is_some_and(|kind| {
            !matches!(kind, ExprKind::Atom(_)) && policy_choice(kind, true, false)
        });
        if selected {
            spec.remove("restart");
        }
        let shutdown = spec
            .get("shutdown")
            .filter(|kind| {
                !matches!(kind, ExprKind::Atom(_) | ExprKind::Integer(_))
                    && policy_choice(kind, false, true)
            })
            .map(|kind| !policy_choice(kind, false, false));
        if shutdown.is_some() {
            spec.remove("shutdown");
        }
        let (id, mut policy) = self.child_policy(spec, span)?;
        if let Some(wide) = shutdown {
            policy.1 = ChildShutdown::FromSpec { wide };
        }
        if selected {
            policy.0 = ChildRestart::FromSpec;
        }
        Ok(Branch {
            id,
            module: module.clone(),
            #[cfg(feature = "independent")]
            site: mfa[0].span.clone(),
            function: function.clone(),
            positions,
            restart: policy.0,
            shutdown: policy.1,
            has_restart: restart_key,
            has_shutdown: shutdown_key,
        })
    }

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
                "child_spec/1 must return a known child specification on every branch",
                span,
            )
        };
        let body = &self.lowered.get(&callback).ok_or_else(unsupported)?.body;
        let branches = collect_fields(body)
            .ok_or_else(unsupported)?
            .into_iter()
            .map(|fields| self.child_branch(fields, span))
            .collect::<Result<Vec<_>, _>>()?;
        #[cfg(feature = "independent")]
        let sites = branches
            .iter()
            .map(|b| (b.site.clone(), b.module.clone()))
            .collect();
        let mut branches = branches.into_iter();
        let mut plan = branches.next().ok_or_else(unsupported)?;
        let mut targets =
            std::collections::BTreeSet::from([(plan.module.clone(), plan.function.clone())]);
        for branch in branches {
            if plan.id != branch.id || plan.positions.len() != branch.positions.len() {
                return Err(self.reject(
                    "EXN-SUPERVISOR",
                    "child_spec/1 branches must agree on child ID and startup arity",
                    span,
                ));
            }
            targets.insert((branch.module, branch.function));
            plan.has_restart &= branch.has_restart;
            plan.has_shutdown &= branch.has_shutdown;
            if plan.restart != branch.restart {
                plan.restart = ChildRestart::FromSpec;
            }
            if plan.shutdown != branch.shutdown {
                plan.shutdown = ChildShutdown::FromSpec {
                    wide: plan.shutdown.can_overflow() || branch.shutdown.can_overflow(),
                };
            }
            for (current, ty) in plan.positions.iter_mut().zip(branch.positions) {
                *current = self.shapes.union([*current, ty]);
            }
        }
        let selected = matches!(plan.restart, ChildRestart::FromSpec);
        let shutdown = matches!(plan.shutdown, ChildShutdown::FromSpec { .. });
        if (selected && !plan.has_restart) || (shutdown && !plan.has_shutdown) {
            return Err(self.reject(
                "EXN-SUPERVISOR",
                "a varying child policy must be explicit in every returning branch",
                span,
            ));
        }
        let select_target = targets.len() > 1;
        let id = plan.id;
        let positions = plan.positions;
        let policy = (plan.restart, plan.shutdown);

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
        if select_target {
            for (index, field) in [(0, "module"), (1, "function")] {
                let start = make(field, self.dot_field(bound_spec(), "start", span)?);
                let index = make(field, (Type::Integer, ExprKind::Integer(index)));
                fields.push(make(
                    field,
                    self.lower_adapter(Adapter::TupleElement, vec![start, index], span)?,
                ));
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
            #[cfg(feature = "independent")]
            sites,
            select_target,
            input: Box::new(input),
            list: Box::new(args),
            positions,
        };
        self.module_starts(id, policy, targets, arguments, &child.id, span)
    }
}

// Read only the result, keeping the full callback for execution. Map.put
// overrides from use GenServer are applied in source order.
type Fields<'a> = BTreeMap<&'a str, &'a ExprKind>;

fn collect_fields(body: &TypedExpr) -> Option<Vec<Fields<'_>>> {
    match &body.kind {
        ExprKind::Block(items) => collect_fields(items.last()?),
        ExprKind::Case { clauses, .. } => {
            collect_branches(clauses.iter().map(|clause| &clause.body))
        }
        ExprKind::Cond(clauses) => collect_branches(clauses.iter().map(|(_, body)| body)),
        ExprKind::Map(entries) => {
            let mut fields = Fields::new();
            for (key, value) in entries {
                let ExprKind::Atom(key) = &key.kind else {
                    return None;
                };
                fields.insert(key, &value.kind);
            }
            Some(vec![fields])
        }
        ExprKind::MapPut {
            map, key, value, ..
        } => {
            let mut branches = collect_fields(map)?;
            let ExprKind::Atom(key) = &key.kind else {
                return None;
            };
            for fields in &mut branches {
                fields.insert(key, &value.kind);
            }
            Some(branches)
        }
        _ => None,
    }
}

fn collect_branches<'a>(bodies: impl Iterator<Item = &'a TypedExpr>) -> Option<Vec<Fields<'a>>> {
    let mut branches = Vec::new();
    for body in bodies {
        if !body.diverges() {
            branches.extend(collect_fields(body)?);
        }
    }
    Some(branches)
}

// Only admit a runtime choice when every branch returns a known policy.
// Conditions, guards and preceding effects still run in child_spec/1.
fn policy_choice(kind: &ExprKind, restart: bool, allow_wide: bool) -> bool {
    match kind {
        ExprKind::Atom(name) if restart => {
            matches!(name.as_str(), "temporary" | "permanent" | "transient")
        }
        ExprKind::Atom(name) => matches!(name.as_str(), "brutal_kill" | "infinity"),
        ExprKind::Integer(ms) => !restart && *ms >= 0 && (allow_wide || u32::try_from(*ms).is_ok()),
        ExprKind::Case { clauses, .. } => {
            !clauses.is_empty()
                && clauses
                    .iter()
                    .all(|c| policy_choice(&c.body.kind, restart, allow_wide))
        }
        ExprKind::Cond(clauses) => {
            !clauses.is_empty()
                && clauses
                    .iter()
                    .all(|(_, body)| policy_choice(&body.kind, restart, allow_wide))
        }
        ExprKind::Block(items) => items
            .last()
            .is_some_and(|item| policy_choice(&item.kind, restart, allow_wide)),
        _ => false,
    }
}
