use super::pattern::{CaseClause, MatchCheck};
use super::{Adapter, Analyzer, ExprKind, FunctionId, Type, TypedExpr};
use crate::compare::Comparison;
use crate::diagnostic::{Diagnostic, Span};
use crate::shapes::Shape;
use std::collections::BTreeSet;

impl Analyzer<'_> {
    pub(super) fn literal_external_equality(
        &self,
        left: &TypedExpr,
        right: &TypedExpr,
    ) -> Option<bool> {
        let external = |operand: &TypedExpr| {
            // Calling a function to obtain the operand can have effects,
            // even when its resulting function identity is known.
            if !matches!(operand.kind, ExprKind::Variable(_) | ExprKind::FunctionRef) {
                return None;
            }
            match self.shapes.get(operand.ty) {
                Some(Shape::Function {
                    remote,
                    id,
                    module_atom,
                }) => Some((*remote, Some((id, module_atom)))),
                Some(Shape::Closure { .. }) => Some((false, None)),
                _ => None,
            }
        };
        let (left_remote, left_id) = external(left)?;
        let (right_remote, right_id) = external(right)?;
        (left_remote || right_remote).then_some(left_remote == right_remote && left_id == right_id)
    }

    pub(super) fn lower_make_fun(
        &mut self,
        arguments: Vec<TypedExpr>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let [module, name, arity] = arguments.as_slice() else {
            unreachable!("resolved make_fun arity")
        };
        let unavailable = |role, span| {
            self.reject(
                "EXN-TYPE-UNRESOLVED",
                format!("native make_fun/3 requires a statically resolved {role}"),
                span,
            )
        };
        let (ty, kind) = if self.invalid_capture_argument(module, Type::ATOM)
            || self.invalid_capture_argument(name, Type::ATOM)
            || self.invalid_capture_argument(arity, Type::Integer)
        {
            self.bad_capture_argument(span)?
        } else {
            let count = self
                .capture_arity(arity)
                .ok_or_else(|| unavailable("arity", &arity.span))?;
            if !(0..=255).contains(&count) {
                self.bad_capture_argument(span)?
            } else {
                // A capture can fail before the final pass can trace its receiver.
                // Check startup assignments before resolving the selected atom.
                #[cfg(feature = "independent")]
                self.check_configured_operand(module)?;
                let module = self
                    .known_dispatch_atom(module)
                    .ok_or_else(|| unavailable("module", &module.span))?;
                let name = self
                    .known_dispatch_atom(name)
                    .ok_or_else(|| unavailable("function", &name.span))?;
                (
                    self.external_capture(&module, &name, count as usize, span)?,
                    ExprKind::FunctionRef,
                )
            }
        };
        let result = TypedExpr {
            id: format!("{}.capture", arity.id),
            span: span.clone(),
            ty,
            kind,
        };
        if matches!(result.kind, ExprKind::FunctionRef) {
            // Preserve the owner as the sole module subject even for a single
            // target. This also evaluates owner, name and arity in source order.
            return Ok(self.single_module_dispatch(arguments, result));
        }
        Ok((
            ty,
            ExprKind::Block(arguments.into_iter().chain([result]).collect()),
        ))
    }

    fn external_capture(
        &mut self,
        module: &str,
        name: &str,
        arity: usize,
        span: &Span,
    ) -> Result<Type, Diagnostic> {
        let id = FunctionId::new(&self.project.module_id(module), name, arity);
        let ty = self.shapes.captured_function(id, true, Some(module));
        let inspected = exnative_syntax::quoted_atoms::inspect_atom(module)
            .zip(exnative_syntax::quoted_atoms::remote_name(name))
            .map(|(printed, function)| format!("&{printed}.{function}/{arity}"));
        if !self
            .shapes
            .register_function_metadata(ty, inspected.as_deref(), Some(module))
        {
            return Err(self.reject("EXN-CALL", "ambiguous external function identity", span));
        }
        Ok(ty)
    }

    pub(super) fn lower_function_exported(
        &mut self,
        arguments: Vec<TypedExpr>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let [module, name, arity] = arguments.as_slice() else {
            unreachable!("resolved function_exported arity")
        };
        let invalid = self.invalid_capture_argument(module, Type::ATOM)
            || self.invalid_capture_argument(name, Type::ATOM)
            || self.invalid_capture_argument(arity, Type::Integer)
            || matches!(arity.kind, ExprKind::LargeInteger(_));
        let (ty, kind) = if invalid {
            self.bad_capture_argument(span)?
        } else {
            let unresolved = |part, span| {
                self.reject(
                    "EXN-TYPE-UNRESOLVED",
                    format!("native function_exported/3 requires a statically resolved {part}"),
                    span,
                )
            };
            let arity = self
                .capture_arity(arity)
                .ok_or_else(|| unresolved("arity", &arity.span))?;
            // The supported BEAM targets use 60-bit signed immediate integers.
            const SMALL_LIMIT: i64 = 1 << 59;
            if !(-SMALL_LIMIT..SMALL_LIMIT).contains(&arity) {
                self.bad_capture_argument(span)?
            } else {
                let name = self
                    .known_dispatch_atom(name)
                    .ok_or_else(|| unresolved("function", &name.span))?;
                let module = match self.literal_module(module) {
                    Some(module) => module,
                    None if module.ty.is_atom() => {
                        return self.export_dispatch(arguments, &name, arity, None);
                    }
                    None => return Err(unresolved("module", &module.span)),
                };
                let exported = u8::try_from(arity).is_ok_and(|arity| {
                    // Every compiled module has module_info/0,1, including
                    // those with no public definitions in the source.
                    if name == "module_info" && arity <= 1 {
                        return self
                            .project
                            .available_modules
                            .binary_search(&module)
                            .is_ok();
                    }
                    let id = FunctionId::new(
                        &self.project.module_id(&module),
                        &name,
                        usize::from(arity),
                    );
                    // A backend ID can omit Elixir. while the lookup must
                    // still distinguish Api from the ordinary atom :Api.
                    self.definitions.get(&id).is_some_and(|def| {
                        def.public && def.module_atom.as_deref().unwrap_or(&id.module) == module
                    }) || (module == "erlang" && Adapter::from_call(&id).is_some())
                });
                let result = exported.to_string();
                (self.shapes.atom(&result), ExprKind::Atom(result))
            }
        };
        let result = TypedExpr {
            id: format!("{}.is_exported", arity.id),
            span: span.clone(),
            ty,
            kind,
        };
        Ok((
            ty,
            ExprKind::Block(arguments.into_iter().chain([result]).collect()),
        ))
    }

    pub(super) fn export_dispatch(
        &mut self,
        arguments: Vec<TypedExpr>,
        function: &str,
        arity: i64,
        capture: Option<(&Span, TypedExpr)>,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let mut modules = BTreeSet::new();
        if let Ok(arity) = u8::try_from(arity) {
            let arity = usize::from(arity);
            if function == "module_info" && arity <= 1 {
                modules.extend(
                    self.project
                        .available_modules
                        .iter()
                        .filter(|name| self.shapes.can_be_atom(arguments[0].ty, name))
                        .cloned(),
                );
            }
            modules.extend(
                self.definitions
                    .iter()
                    .filter(|(id, def)| id.name == function && id.arity == arity && def.public)
                    .map(|(id, def)| def.module_atom.clone().unwrap_or_else(|| id.module.clone())),
            );

            let erlang = FunctionId::new("erlang", function, arity);
            if Adapter::from_call(&erlang).is_some() {
                modules.insert("erlang".into());
            }
        }

        let make = |label: &str, ty, kind| TypedExpr {
            id: format!("{}.function_exported.{label}", arguments[0].id),
            span: arguments[0].span.clone(),
            ty,
            kind,
        };

        let mut cases = Vec::with_capacity(modules.len() + 1);
        for name in modules {
            // A matching export is callable here only if the receiver can
            // evaluate to its exact atom. This says nothing about whether
            // the source spelled the receiver as an alias or a literal.
            let atom = self.shapes.atom(&name);
            if !self.shapes.overlaps(arguments[0].ty, atom) {
                continue;
            }
            let receiver = make(
                "module",
                arguments[0].ty,
                ExprKind::CaseValue {
                    subject: 0,
                    steps: Vec::new(),
                },
            );
            let expected = make(&name, atom, ExprKind::Atom(name.clone()));
            let equal = ExprKind::Compare(
                Comparison::ExactEqual,
                Box::new(receiver),
                Box::new(expected),
            );
            let body = if let Some((span, _)) = &capture {
                // The equality check above proves this particular receiver.
                TypedExpr {
                    ty: self.external_capture(&name, function, arity as usize, span)?,
                    kind: ExprKind::FunctionRef,
                    span: (*span).clone(),
                    id: format!("{}.capture.{name}", arguments[0].id),
                }
            } else {
                make(
                    &name,
                    self.shapes.atom("true"),
                    ExprKind::Atom("true".into()),
                )
            };
            cases.push(CaseClause {
                checks: vec![MatchCheck::Predicate(make("matches", Type::ATOM, equal))],
                bindings: Vec::new(),
                guards: Vec::new(),
                body,
            });
        }

        cases.push(CaseClause {
            checks: Vec::new(),
            bindings: Vec::new(),
            guards: Vec::new(),
            body: capture.map_or_else(
                || {
                    make(
                        "missing",
                        self.shapes.atom("false"),
                        ExprKind::Atom("false".into()),
                    )
                },
                |(_, fallback)| fallback,
            ),
        });
        Ok(self.module_dispatch(arguments, cases))
    }

    fn invalid_capture_argument(&self, argument: &TypedExpr, domain: Type) -> bool {
        !self.shapes.overlaps(argument.ty, domain)
    }

    fn capture_arity(&self, argument: &TypedExpr) -> Option<i64> {
        match &argument.kind {
            ExprKind::Integer(value) => Some(*value),
            ExprKind::ListLength { value, .. } => match self.shapes.get(value.ty) {
                Some(Shape::List(None)) => Some(0),
                Some(Shape::ListPrefix { facts, .. }) if facts.rest.is_none() => {
                    i64::try_from(facts.head.len()).ok()
                }
                _ => None,
            },
            _ => None,
        }
    }

    fn bad_capture_argument(&mut self, span: &Span) -> Result<(Type, ExprKind), Diagnostic> {
        let badarg = self.shapes.atom("badarg");
        self.lower_adapter(
            Adapter::ErlangError,
            vec![TypedExpr {
                id: "make_fun.badarg".into(),
                span: span.clone(),
                ty: badarg,
                kind: ExprKind::Atom("badarg".into()),
            }],
            span,
        )
    }
}
