use super::{
    Adapter, Analyzer, CaseClause, Comparison, ExprKind, FunctionId, MatchCheck, MatchFailure,
    MatchStep, Shape, Type, TypedExpr,
};
use crate::diagnostic::{Diagnostic, Span};

impl Analyzer<'_> {
    // Follow only expressions whose result becomes the module. Walking
    // all descendants would also mark conditions and discarded values.
    fn configured_receiver(
        &mut self,
        expr: &TypedExpr,
        candidates: &[(String, FunctionId)],
    ) -> Result<(), Diagnostic> {
        match &expr.kind {
            ExprKind::Block(items) => {
                if let Some(result) = items.last() {
                    self.configured_receiver(result, candidates)?
                }
            }
            ExprKind::Case { clauses, .. } => {
                for clause in clauses {
                    self.configured_receiver(&clause.body, candidates)?
                }
            }
            ExprKind::EnvRead { cell, present, .. }
                if matches!(present.kind, ExprKind::EnvValue) =>
            {
                let entry = &mut self.env.cells[*cell];
                let super::EnvKey::Application(app, key) = &entry.name else {
                    return Ok(());
                };
                let Some(TypedExpr {
                    kind: ExprKind::Atom(atom),
                    ..
                }) = &entry.initial
                else {
                    return Ok(());
                };
                entry.module_receiver = true;
                // A compiled module may lack this particular export. Keep
                // ordinary UndefinedFunctionError semantics in that case.
                if candidates.iter().any(|(name, _)| name == atom)
                    || self
                        .definitions
                        .iter()
                        .any(|(id, f)| f.module_atom.as_ref().unwrap_or(&id.module) == atom)
                {
                    return Ok(());
                }
                let name = atom
                    .strip_prefix("Elixir.")
                    .map_or_else(|| format!(":{atom}"), str::to_owned);
                let message = format!(
                    r"configuration names module {name}
(config :{app}, :{key}), which is not compiled into this executable

  ExNative compiles a closed world: every module a program can call is built
  into the executable when you compile it. A native executable has no code
  loader, so it cannot load a module at run time the way a BEAM node can.
  This is a deliberate difference from standard Elixir.

  To fix it, do one of these:
  * add {name} to the project or to a dependency the build includes;
  * correct the module name in the configuration;
  * if the module is chosen at run time (config/runtime.exs or an
    environment variable), limit the choice to modules compiled into the
    executable, and name them in build-time configuration.

  See docs/decisions/0011-closed-world-modules.md."
                );
                return Err(self.reject("EXN-CONFIG-MODULE", message, &expr.span));
            }
            _ => (),
        }
        Ok(())
    }

    pub(super) fn apply_mfa(
        &mut self,
        module: TypedExpr,
        function: TypedExpr,
        arguments: TypedExpr,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let unavailable = |part, span| {
            self.reject(
                "EXN-TYPE-UNRESOLVED",
                format!("apply/3 needs a statically resolved {part}"),
                span,
            )
        };
        let name = self
            .literal_module(&function)
            .ok_or_else(|| unavailable("function", &function.span))?;
        let public_module = match self.literal_module(&module) {
            Some(module) => module,
            None => {
                if module.ty.is_atom()
                    && let ExprKind::List { items, tail: None } = arguments.kind
                {
                    return self.apply_runtime_module(module, function, &name, items, span);
                }
                return Err(unavailable("module", &module.span));
            }
        };
        let module_name = public_module
            .strip_prefix("Elixir.")
            .unwrap_or(&public_module);

        if let ExprKind::List { items, tail: None } = arguments.kind {
            let target = FunctionId::new(module_name, &name, items.len());
            let adapter = self.resolve_call(&target, true, span)?;
            let (ty, kind) = self.lower_call(target, adapter, items, span)?;
            return Ok((
                ty,
                ExprKind::Block(vec![
                    module,
                    function,
                    TypedExpr {
                        id: arguments.id,
                        span: arguments.span,
                        ty,
                        kind,
                    },
                ]),
            ));
        }

        let arities: Vec<_> = (0..=255)
            .filter(|&arity| {
                let id = FunctionId::new(module_name, &name, arity);
                self.definitions
                    .get(&id)
                    .is_some_and(|function| function.public)
                    || Adapter::from_call(&id).is_some()
            })
            .collect();
        if arities.is_empty() {
            return Err(self.reject(
                "EXN-CALL",
                format!("no native definition for statically resolved {module_name}.{name}"),
                span,
            ));
        }

        let lists = self.shapes.alternatives(&arguments.ty).to_vec();
        let literal_prefix = match &arguments.kind {
            ExprKind::List { items, .. } => items.as_slice(),
            _ => &[],
        };
        let literal_target = matches!(&module.kind, ExprKind::Atom(_))
            && matches!(&function.kind, ExprKind::Atom(_));
        let input = |ty, steps: Vec<MatchStep>| TypedExpr {
            id: format!("{}.mfa", arguments.id),
            span: arguments.span.clone(),
            ty,
            kind: ExprKind::CaseValue {
                subject: if literal_target { 0 } else { 2 },
                steps,
            },
        };
        let mut clauses = Vec::new();
        for (index, list) in lists.iter().copied().enumerate() {
            let variant = || {
                if lists.len() == 1 {
                    Vec::new()
                } else {
                    vec![MatchCheck::Variant {
                        value: input(arguments.ty, Vec::new()),
                        member: index,
                        id: index,
                    }]
                }
            };
            let list_steps: Vec<_> = (lists.len() != 1)
                .then_some(MatchStep::Variant(index))
                .into_iter()
                .collect();
            let fallback = if let Some(element) = self.shapes.list_element(list) {
                let facts = match self.shapes.get(list) {
                    Some(Shape::ListPrefix { facts, .. }) => Some(facts.clone()),
                    _ => None,
                };
                for &arity in &arities {
                    if (arity != 0 && element.is_none())
                        || facts.as_ref().is_some_and(|facts| {
                            arity < facts.head.len()
                                || (facts.rest.is_none() && arity != facts.head.len())
                        })
                    {
                        continue;
                    }
                    let prefix = lists.len();
                    let mut next_slot = prefix + 1;
                    let mut checks = variant();
                    checks.push(MatchCheck::ListPrefix {
                        value: input(list, list_steps.clone()),
                        id: prefix,
                        len: arity,
                        exact: true,
                    });
                    let args = (0..arity)
                        .map(|index| {
                            if let Some(TypedExpr {
                                kind: ExprKind::Atom(atom),
                                id,
                                span,
                                ..
                            }) = literal_prefix.get(index)
                            {
                                return TypedExpr {
                                    id: id.clone(),
                                    span: span.clone(),
                                    ty: Type::ATOM,
                                    kind: ExprKind::Atom(atom.clone()),
                                };
                            }
                            let stored = element.expect("nonempty argument list");
                            let ty = facts
                                .as_ref()
                                .and_then(|facts| facts.field(index))
                                .unwrap_or(stored);
                            self.narrow_list_item(
                                input(stored, vec![MatchStep::ListItem { prefix, index }]),
                                ty,
                                &mut checks,
                                &mut next_slot,
                            )
                        })
                        .collect();
                    let target = FunctionId::new(module_name, &name, arity);
                    let adapter = self.resolve_call(&target, true, span)?;
                    let (ty, kind) = self.lower_call(target, adapter, args, span)?;
                    clauses.push(CaseClause {
                        checks,
                        bindings: Vec::new(),
                        guards: Vec::new(),
                        body: TypedExpr {
                            id: format!("{}.mfa.{index}.{arity}", arguments.id),
                            span: span.clone(),
                            ty,
                            kind,
                        },
                    });
                }
                ExprKind::UndefinedMfa {
                    module: public_module.clone(),
                    function: name.clone(),
                    arguments: Box::new(input(list, list_steps)),
                }
            } else {
                let details = if matches!(
                    self.shapes.get(list),
                    Some(Shape::ImproperCons { .. } | Shape::ImproperList { .. })
                ) {
                    "  * 3rd argument: not a proper list\n"
                } else {
                    "  * 3rd argument: not a list\n"
                };
                ExprKind::BifArgumentError {
                    details: super::BifArgumentDetails::Literal(details.into()),
                    origin: self.source_origin(),
                }
            };
            clauses.push(CaseClause {
                checks: variant(),
                bindings: Vec::new(),
                guards: Vec::new(),
                body: TypedExpr {
                    id: format!("{}.mfa.invalid.{index}", arguments.id),
                    span: span.clone(),
                    ty: Type::ATOM,
                    kind: fallback,
                },
            });
        }
        let subjects = if literal_target {
            vec![arguments]
        } else {
            vec![module, function, arguments]
        };
        Ok(self.case_expression(subjects, clauses, false, MatchFailure::Unreachable))
    }

    fn apply_runtime_module(
        &mut self,
        module: TypedExpr,
        function: TypedExpr,
        name: &str,
        arguments: Vec<TypedExpr>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let arity = arguments.len();
        for module in ["Code", "Module", "code"] {
            let target = FunctionId::new(module, name, arity);
            if super::runtime_code::needs_runtime_code(&target) {
                return Err(self.reject(
                    "EXN-RUNTIME-CODE",
                    format!("runtime-selected apply/3 could call {target}, which requires runtime code evaluation or loading"),
                    span,
                ));
            }
        }
        let mut candidates: Vec<_> = self
            .definitions
            .iter()
            .filter(|(id, definition)| id.name == name && id.arity == arity && definition.public)
            .map(|(id, definition)| {
                let atom = definition.module_atom.as_ref().unwrap_or(&id.module);
                (atom.clone(), id.clone())
            })
            .collect();
        let bif = FunctionId::new("erlang", name, arity);
        if !candidates.iter().any(|(atom, _)| atom == "erlang")
            && Adapter::from_call(&bif).is_some()
        {
            candidates.push(("erlang".into(), bif));
        }
        self.configured_receiver(&module, &candidates)?;
        let candidates = candidates
            .into_iter()
            .map(|(atom, target)| {
                let adapter = self.resolve_call(&target, true, span)?;
                Ok((atom, target, adapter))
            })
            .collect::<Result<_, Diagnostic>>()?;
        let operands = [module, function].into_iter().chain(arguments).collect();
        self.dispatch_external_call(operands, 2, name, candidates, span)
    }

    pub(super) fn dispatch_external_call(
        &mut self,
        operands: Vec<TypedExpr>,
        first_argument: usize,
        name: &str,
        candidates: Vec<(String, FunctionId, Option<Adapter>)>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let id = |suffix: &str| format!("{}.external.{suffix}", operands[0].id);
        let input = |subject: usize| TypedExpr {
            id: id(&format!("operand.{subject}")),
            span: operands[subject].span.clone(),
            ty: operands[subject].ty,
            kind: ExprKind::CaseValue {
                subject,
                steps: Vec::new(),
            },
        };
        let arity = operands.len() - first_argument;
        let mut clauses = Vec::with_capacity(candidates.len() + 1);
        // Evaluate operands once before entering any candidate branch.
        for (atom, target, adapter) in candidates {
            let arguments = (first_argument..operands.len())
                .map(|subject| {
                    let mut projected = input(subject);
                    if let Some(atom) = self.literal_module(&operands[subject]) {
                        projected.kind = ExprKind::Atom(atom);
                    }
                    projected
                })
                .collect();
            let (ty, kind) = self.lower_call(target, adapter, arguments, span)?;
            let check = TypedExpr {
                id: id("matches"),
                span: span.clone(),
                ty: Type::ATOM,
                kind: ExprKind::Compare(
                    Comparison::ExactEqual,
                    Box::new(input(0)),
                    Box::new(TypedExpr {
                        id: id("provider"),
                        span: span.clone(),
                        ty: Type::ATOM,
                        kind: ExprKind::Atom(atom),
                    }),
                ),
            };
            clauses.push(CaseClause {
                checks: vec![MatchCheck::Predicate(check)],
                bindings: Vec::new(),
                guards: Vec::new(),
                body: TypedExpr {
                    id: id("call"),
                    span: span.clone(),
                    ty,
                    kind,
                },
            });
        }
        clauses.push(CaseClause {
            checks: Vec::new(),
            bindings: Vec::new(),
            guards: Vec::new(),
            body: TypedExpr {
                id: id("undefined"),
                span: span.clone(),
                ty: Type::ATOM,
                kind: ExprKind::UndefinedExternalCall {
                    module: Box::new(input(0)),
                    function: name.into(),
                    arity,
                },
            },
        });
        Ok(self.case_expression(operands, clauses, true, MatchFailure::Unreachable))
    }
}
