//! Supervisor accepts a module or {module, input}. Read static policy and
//! startup identity from the typed callback. Run that same callback in the
//! caller to obtain the actual argument, including any effects it performs.
use super::super::{Adapter, ListAccess};
use super::{
    Analyzer, BTreeMap, Diagnostic, ExprKind, FunctionId, SupervisorChild, Type, TypedExpr,
};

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
        let (module, input) = match child.kind {
            ExprKind::Atom(module) => (
                module,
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
            ),
            ExprKind::Tuple(pair) => {
                let Ok([module, input]) = <[_; 2]>::try_from(pair) else {
                    return Err(self.with_path(invalid()));
                };
                let ExprKind::Atom(module) = module.kind else {
                    return Err(self.with_path(invalid()));
                };
                (module, input)
            }
            _ => return Err(self.with_path(invalid())),
        };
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
            self.reject("EXN-SUPERVISOR",
            "child_spec/1 must return a map with static policy and a literal {module, function, [argument]} start",span)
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
        if items.len() != 1 {
            return Err(unsupported());
        }
        let target = FunctionId::new(
            module.strip_prefix("Elixir.").unwrap_or(module),
            function,
            1,
        );
        let (id, policy) = self.child_policy(spec, span)?;

        let bound = make("input", (input.ty, ExprKind::SupervisorArgument(0)));
        let call = make("spec", (ty, ExprKind::Call(callback, vec![bound])));
        let start = make("mfa", self.dot_field(call, "start", span)?);
        let index = make("position", (Type::Integer, ExprKind::Integer(2)));
        let args = make(
            "arguments",
            self.lower_adapter(Adapter::TupleElement, vec![start, index], span)?,
        );
        let arg = make(
            "head",
            self.lower_adapter(Adapter::ListAccess(ListAccess::Head), vec![args], span)?,
        );
        let mut plan = self.plan_child(id, policy, target, vec![arg], &child.id, span)?;
        plan.arguments.spec_input = Some(Box::new(input));
        Ok(plan)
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
