mod config_receiver;
mod mixed;
use super::{
    Adapter, Analyzer, CaseClause, Comparison, ExprKind, FunctionId, MatchCheck, MatchFailure,
    MatchStep, Shape, Type, TypedExpr,
};
use crate::diagnostic::{Diagnostic, Span};

impl FunctionId {
    pub(crate) fn adapter(&self) -> Option<Adapter> {
        Adapter::from_call(self)
    }
}

impl Analyzer<'_> {
    // Only the dispatch or capture site establishes the role. A singleton
    // module inventory is not an exact set. Callers must still evaluate
    // the operand, including any effects of computing the receiver.
    pub(super) fn known_dispatch_atom(&self, target: &TypedExpr) -> Option<String> {
        self.literal_module(target).or_else(|| {
            let names = self.shapes.exact_atoms(target.ty)?;
            (names.len() == 1).then(|| names.first().unwrap().clone())
        })
    }

    // A variable can be known to name a missing module, including nil
    // behind an export guard. Keep the call catchable if it executes.
    // Unsupported functions on present modules still need diagnostics.
    pub(super) fn absent_variable_receiver(&self, target: &TypedExpr, public: &str) -> bool {
        cfg!(feature = "independent")
            && matches!(target.kind, ExprKind::Variable(_))
            && self
                .project
                .available_modules
                .binary_search_by(|m| m.as_str().cmp(public))
                .is_err()
            && !matches!(
                self.project.module_id(public).as_ref(),
                "Code" | "Module" | "code"
            )
            && !self
                .definitions
                .values()
                .any(|def| def.module_atom.as_ref().unwrap_or(&def.module) == public)
    }

    pub(super) fn receiver_conflict(&self, atom: &str, name: &str, arity: usize) -> bool {
        let key = self.project.module_id(atom);
        let module = key.as_ref();
        let id = FunctionId::new(module, name, arity);
        if let Some(declared) = self
            .definitions
            .get(&id)
            .and_then(|def| def.module_atom.as_deref())
        {
            return declared != atom;
        }
        // Primitive adapters need no definition. Compare against the exact
        // module registry before accepting the shortened backend ID.
        let known = |name: &str| {
            self.project
                .available_modules
                .binary_search_by(|m| m.as_str().cmp(name))
                .is_ok()
        };
        !known(atom)
            && if atom == module {
                known(&format!("Elixir.{module}"))
            } else {
                !module.starts_with("Elixir.") && known(module)
            }
    }

    pub(super) fn apply_mfa(
        &mut self,
        module: TypedExpr,
        function: TypedExpr,
        arguments: TypedExpr,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let configured = self.callback_module(&module)?;
        let unavailable = |part, span| {
            self.reject(
                "EXN-TYPE-UNRESOLVED",
                format!("apply/3 needs a statically resolved {part}"),
                span,
            )
        };
        let name = self
            .literal_module(&function)
            .or_else(|| self.callback_function(&function))
            .ok_or_else(|| unavailable("function", &function.span))?;
        let public_module = match self.literal_module(&module).or(configured) {
            Some(module) => module,
            None => {
                if let ExprKind::List { items, tail: None } = arguments.kind {
                    if module.ty.is_atom() {
                        return self.apply_runtime_module(module, function, &name, items, span);
                    }
                    if let Some(Shape::Union(members)) = self.shapes.get(module.ty)
                        && let Some(index) = members.iter().position(|t| t.is_atom())
                    {
                        return self
                            .apply_mixed_module(module, function, &name, items, index, span);
                    }
                }
                return Err(unavailable("module", &module.span));
            }
        };
        let key = self.project.module_id(&public_module);
        let module_name = key.as_ref();
        // A propagated receiver can identify a missing module just as
        // precisely as a present one. Specializing the former must retain
        // apply/3's argument checks and catchable undef. Do not treat an
        // unsupported function in a known module as a missing module.
        let absent_receiver = self.absent_variable_receiver(&module, &public_module);
        #[cfg(feature = "independent")]
        if absent_receiver {
            self.check_configured_operand(&module)?;
        }

        if let ExprKind::List { items, tail: None } = arguments.kind {
            if self.receiver_conflict(&public_module, &name, items.len())
                || (absent_receiver
                    && FunctionId::new(module_name, &name, items.len())
                        .adapter()
                        .is_none())
            {
                let operands = [module, function].into_iter().chain(items).collect();
                return self.dispatch_external_call(operands, 2, &name, vec![], span);
            }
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

        let mut conflicting_target = false;
        let mut runtime_code = None;
        let arities: Vec<_> = (0..=255)
            .filter(|&arity| {
                let id = FunctionId::new(module_name, &name, arity);
                if super::runtime_code::needs_runtime_code(&id) {
                    runtime_code.get_or_insert_with(|| id.clone());
                }
                if self.receiver_conflict(&public_module, &name, arity) {
                    conflicting_target = true;
                    return false;
                }
                self.definitions
                    .get(&id)
                    .is_some_and(|function| function.public)
                    || id.adapter().is_some()
            })
            .collect();
        // A different receiver with the same backend ID must reach the
        // ordinary list length and error handling below.
        if arities.is_empty()
            && !conflicting_target
            && let Some(target) = runtime_code
        {
            return Err(self.reject(
                "EXN-RUNTIME-CODE",
                format!("{target} requires runtime code evaluation or loading"),
                span,
            ));
        }
        if arities.is_empty() && !conflicting_target && !absent_receiver {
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
                                    ty: self.shapes.atom(atom),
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

    pub(super) fn apply_runtime_module(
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
        if !candidates.iter().any(|(atom, _)| atom == "erlang") && bif.adapter().is_some() {
            candidates.push(("erlang".into(), bif));
        }
        self.configured_receiver(&module, &candidates)?;
        // Use the same receiver domain as function_exported/3. A caller
        // with an identically named callback need not become recursive
        // just because a different module implements that callback.
        let candidates = candidates
            .into_iter()
            .filter(|(atom, _)| self.shapes.can_be_atom(module.ty, atom))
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
                        projected.ty = self.shapes.atom(&atom);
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
                        ty: self.shapes.atom(&atom),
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
        Ok(self.module_dispatch(operands, clauses))
    }
}
