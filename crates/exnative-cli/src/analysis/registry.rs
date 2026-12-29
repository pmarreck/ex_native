use super::{
    Adapter, Analyzer, CaseClause, EtsCall, EtsOperation, ExprKind, FunctionId, MatchFailure,
    Shape, Type, TypedExpr,
};
use crate::analysis::Capability;
use crate::diagnostic::{Diagnostic, Span};
use crate::shapes::Shapes;

impl Analyzer<'_> {
    // The first lowering pass can see a select before the registrations
    // that determine its result. Check only reached calls after convergence.
    pub(super) fn check_registry_projections(&self) -> Result<(), Diagnostic> {
        if !self
            .reachability
            .capabilities
            .contains_key(&Capability::ETS_SELECT_PROJECTION)
        {
            return Ok(());
        }
        for function in self.lowered.values() {
            let mut missing = None;
            function.body.walk(&mut |expr| {
                if let ExprKind::Ets(call) = &expr.kind
                    && call.operation == EtsOperation::SelectMany
                    && call.projection.is_none()
                    && !self.shapes.is_empty_list(call.args[1].ty)
                {
                    missing.get_or_insert_with(|| call.args[1].span.clone());
                }
            });
            if let Some(span) = missing {
                return Err(self.reject(
                    "EXN-REGISTRY-UNSUPPORTED",
                    "native Registry.select cannot determine the match result type",
                    &span,
                ));
            }
        }
        Ok(())
    }

    pub(super) fn registry_projection(
        &mut self,
        specification: &TypedExpr,
        source: super::ets_projection::ProjectionSource,
    ) -> Option<Type> {
        let rows = self.ets_row?;
        let registration_rows: Vec<_> = self
            .shapes
            .alternatives(&rows)
            .iter()
            .copied()
            .filter(|&row| registry_key_row(&self.shapes, row))
            .collect();
        if registration_rows.is_empty() {
            return None;
        }
        let rows = self.shapes.union(registration_rows);
        self.ets_projection_for(specification, rows, source)
            .or_else(|| match source {
                super::ets_projection::ProjectionSource::RegistryTriples => {
                    super::ets_projection::registry::projection(
                        &mut self.shapes,
                        specification.ty,
                        rows,
                    )
                }
                _ => None,
            })
    }

    pub(super) fn registry_select(
        &mut self,
        registry: TypedExpr,
        specification: TypedExpr,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        use super::ets_projection::ProjectionSource;
        let visible = self.registry_spec_visible(&specification);
        let (specification, source) = if visible
            && matches!(specification.kind, ExprKind::List { tail: None, .. })
        {
            (
                self.group_registry_spec(specification)?,
                ProjectionSource::RegistryGrouped,
            )
        } else {
            if !visible {
                let Some(clauses) =
                    super::ets_projection::registry::clauses(&self.shapes, specification.ty)
                else {
                    return Err(self.reject(
                        "EXN-REGISTRY-UNSUPPORTED",
                        "native Registry.select requires a statically visible match specification",
                        &specification.span,
                    ));
                };
                if clauses.is_empty() {
                    let helper = FunctionId::new("ExNative.Native.Registry", "empty_projection", 2);
                    return self.lower_call(helper, None, vec![registry, specification], span);
                }
            }
            (specification, ProjectionSource::RegistryTriples)
        };
        let registry_value = case_subject(&registry, 0);
        let spec_value = case_subject(&specification, 1);
        // The case subject evaluates the caller expression exactly once.
        // Group its returned clauses only after selecting a runtime branch.
        let spec_value = if matches!(source, ProjectionSource::RegistryTriples) {
            let helper = FunctionId::new("ExNative.Native.Registry", "projection_spec", 1);
            let (ty, kind) = self.lower_call(helper, None, vec![spec_value], span)?;
            TypedExpr {
                id: format!("{}.registry-spec", specification.id),
                span: span.clone(),
                ty,
                kind,
            }
        } else {
            spec_value
        };
        let helper = FunctionId::new("ExNative.Native.Registry", "projection_tables", 1);
        let (tables_type, tables_kind) =
            self.lower_call(helper, None, vec![registry_value], span)?;
        let tables = TypedExpr {
            id: format!("{}.registry-tables", registry.id),
            span: span.clone(),
            ty: tables_type,
            kind: tables_kind,
        };
        let projection = self.registry_projection(&specification, source);
        self.record_adapter(Adapter::Ets(EtsOperation::Select));
        for capability in [
            Capability::ETS,
            Capability::ETS_PATTERN,
            Capability::ETS_MATCH_SPEC,
            Capability::ETS_SELECT_PROJECTION,
        ] {
            self.record_capability(capability, "Registry.select/2");
        }
        let ty = self.shapes.list(projection);
        let body = TypedExpr {
            id: format!("{}.registry-select", registry.id),
            span: span.clone(),
            ty,
            kind: ExprKind::Ets(EtsCall {
                operation: EtsOperation::SelectMany,
                args: vec![tables, spec_value],
                rows: Vec::new(),
                reference: self.shapes.actor_reference(),
                element: None,
                projection,
            }),
        };
        Ok((
            ty,
            ExprKind::Case {
                module_subject: None,
                subjects: vec![registry, specification],
                clauses: vec![CaseClause {
                    checks: Vec::new(),
                    bindings: Vec::new(),
                    guards: Vec::new(),
                    body,
                }],
                exhaustive: true,
                failure: MatchFailure::Case,
            },
        ))
    }

    fn group_registry_spec(&mut self, specification: TypedExpr) -> Result<TypedExpr, Diagnostic> {
        let ExprKind::List { items, tail: None } = specification.kind else {
            return Err(self.reject(
                "EXN-REGISTRY-UNSUPPORTED",
                "native Registry.select requires a statically visible match specification",
                &specification.span,
            ));
        };
        let mut grouped = Vec::with_capacity(items.len());
        for clause in items {
            let ExprKind::Tuple(fields) = clause.kind else {
                return Err(invalid_registry_projection(self, &clause.span));
            };
            let Ok([head, guards, body]) = <[TypedExpr; 3]>::try_from(fields) else {
                return Err(invalid_registry_projection(self, &clause.span));
            };
            let ExprKind::Tuple(pattern) = head.kind else {
                return Err(invalid_registry_projection(self, &head.span));
            };
            let Ok([key, owner, value]) = <[TypedExpr; 3]>::try_from(pattern) else {
                return Err(invalid_registry_projection(self, &head.span));
            };
            let pair = self.registry_tuple(
                format!("{}.owner-value", head.id),
                head.span.clone(),
                vec![owner, value],
            );
            let head =
                self.registry_tuple(format!("{}.grouped", head.id), head.span, vec![key, pair]);
            grouped.push(self.registry_tuple(
                format!("{}.grouped", clause.id),
                clause.span,
                vec![head, guards, body],
            ));
        }
        let (ty, kind) = self.list_literal(grouped, None)?;
        Ok(TypedExpr {
            id: specification.id,
            span: specification.span,
            ty,
            kind,
        })
    }

    fn registry_tuple(&mut self, id: String, span: Span, fields: Vec<TypedExpr>) -> TypedExpr {
        let ty = self
            .shapes
            .tuple(fields.iter().map(|field| field.ty).collect());
        TypedExpr {
            id,
            span,
            ty,
            kind: ExprKind::Tuple(fields),
        }
    }
    pub(super) fn registry_dispatcher(
        &mut self,
        dispatcher: TypedExpr,
    ) -> Result<TypedExpr, Diagnostic> {
        if self
            .shapes
            .alternatives(&dispatcher.ty)
            .iter()
            .all(|&member| self.shapes.function_arity(member) == Some(1))
        {
            return Ok(dispatcher);
        }
        let unsupported = |analyzer: &Self| {
            analyzer.reject(
                "EXN-REGISTRY-UNSUPPORTED",
                "native Registry dispatch needs an arity-one function or a literal module, function, and argument list",
                &dispatcher.span,
            )
        };
        let ExprKind::Tuple(fields) = dispatcher.kind else {
            return Err(unsupported(self));
        };
        let Ok([module, function, arguments]) = <[TypedExpr; 3]>::try_from(fields) else {
            return Err(unsupported(self));
        };
        let function_expr = function;
        let Some(function) = self
            .literal_module(&function_expr)
            .or_else(|| self.callback_function(&function_expr))
            .or_else(|| {
                self.shapes
                    .singleton_atom(function_expr.ty)
                    .map(str::to_owned)
            })
        else {
            return Err(unsupported(self));
        };
        let ExprKind::List { items, tail: None } = arguments.kind else {
            return Err(unsupported(self));
        };
        let (ty, kind) = if let Some(name) = self
            .literal_module(&module)
            .or(self.callback_module(&module)?)
        {
            let (ty, kind) = self.registry_callback(&name, &function, items, &dispatcher.span)?;
            if matches!(
                function_expr.kind,
                ExprKind::Atom(_) | ExprKind::Variable(_)
            ) {
                (ty, kind)
            } else {
                let callback = TypedExpr {
                    id: format!("{}.callback", dispatcher.id),
                    span: dispatcher.span.clone(),
                    ty,
                    kind,
                };
                (ty, ExprKind::Block(vec![function_expr, callback]))
            }
        } else {
            // Capture the module before evaluating the extra arguments.
            // Branch on the captured value only after all effects have run.
            let ty = module.ty;
            let inputs = [module, function_expr].into_iter().chain(items).collect();
            self.select_server_module(
                ty,
                super::gen_server::Selector::Registry,
                inputs,
                |analyzer, name, mut args| {
                    analyzer.registry_callback(
                        &name,
                        &function,
                        args.split_off(2),
                        &dispatcher.span,
                    )
                },
            )?
        };
        Ok(TypedExpr {
            ty,
            kind,
            ..dispatcher
        })
    }

    fn registry_callback(
        &mut self,
        module: &str,
        function: &str,
        items: Vec<TypedExpr>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let target = FunctionId::new(&self.project.module_id(module), function, items.len() + 1);
        self.resolve_call(&target, true, span)?;
        self.record_capability(Capability::REGISTRY_MFA_DISPATCH, "Registry.dispatch/3,4");
        let (ty, kind) = if items.is_empty() {
            (self.shapes.function(target, true), ExprKind::FunctionRef)
        } else {
            let captures = items.iter().map(|item| item.ty).collect();
            (
                self.shapes.bind_trailing_arguments(target, captures),
                ExprKind::Tuple(items),
            )
        };
        Ok((ty, kind))
    }
}

fn case_subject(expression: &TypedExpr, subject: usize) -> TypedExpr {
    TypedExpr {
        id: format!("{}.selector", expression.id),
        span: expression.span.clone(),
        ty: expression.ty,
        kind: ExprKind::CaseValue {
            subject,
            steps: Vec::new(),
        },
    }
}

fn registry_key_row(shapes: &Shapes, row: Type) -> bool {
    let Some(Shape::Tuple(fields)) = shapes.get(row) else {
        return false;
    };
    let [_, pair] = fields.as_slice() else {
        return false;
    };
    matches!(
        shapes.get(*pair),
        Some(Shape::Tuple(fields))
            if matches!(fields.as_slice(), [owner, _] if matches!(shapes.get(*owner), Some(Shape::ActorPid)))
    )
}

fn invalid_registry_projection(analyzer: &Analyzer<'_>, span: &Span) -> Diagnostic {
    analyzer.reject(
        "EXN-REGISTRY-UNSUPPORTED",
        "native Registry.select expects match clauses with a three-field tuple head",
        span,
    )
}

impl Adapter {
    pub(super) fn registry_function(name: &str, arity: usize) -> Option<Self> {
        match (name, arity) {
            ("start_link", 1) => Some(Self::RegistryFunction("Registry.start_link/1")),
            ("register", 3) => Some(Self::RegistryFunction("Registry.register/3")),
            ("lookup", 2) => Some(Self::RegistryFunction("Registry.lookup/2")),
            ("whereis_name", 1) => Some(Self::RegistryFunction("Registry.whereis_name/1")),
            ("register_name", 2) => Some(Self::RegistryFunction("Registry.register_name/2")),
            ("unregister_name", 1) => Some(Self::RegistryFunction("Registry.unregister_name/1")),
            ("send", 2) => Some(Self::RegistryFunction("Registry.send/2")),
            ("unregister", 2) => Some(Self::RegistryFunction("Registry.unregister/2")),
            ("keys", 2) => Some(Self::RegistryFunction("Registry.keys/2")),
            ("values", 3) => Some(Self::RegistryFunction("Registry.values/3")),
            ("count", 1) => Some(Self::RegistryFunction("Registry.count/1")),
            ("lock", 3) => Some(Self::RegistryFunction("Registry.lock/3")),
            ("count_select", 2) => Some(Self::RegistryFunction("Registry.count_select/2")),
            ("select", 2) => Some(Self::RegistryFunction("Registry.select/2")),
            ("meta", 2) => Some(Self::RegistryFunction("Registry.meta/2")),
            ("dispatch", 3) => Some(Self::RegistryFunction("Registry.dispatch/3")),
            ("dispatch", 4) => Some(Self::RegistryFunction("Registry.dispatch/4")),
            ("put_meta", 3) => Some(Self::RegistryFunction("Registry.put_meta/3")),
            ("delete_meta", 2) => Some(Self::RegistryFunction("Registry.delete_meta/2")),
            ("match", 3) => Some(Self::RegistryFunction("Registry.match/3")),
            ("match", 4) => Some(Self::RegistryFunction("Registry.match/4")),
            ("count_match", 3) => Some(Self::RegistryFunction("Registry.count_match/3")),
            ("count_match", 4) => Some(Self::RegistryFunction("Registry.count_match/4")),
            ("unregister_match", 3) => Some(Self::RegistryFunction("Registry.unregister_match/3")),
            ("unregister_match", 4) => Some(Self::RegistryFunction("Registry.unregister_match/4")),
            ("update_value", 3) => Some(Self::RegistryFunction("Registry.update_value/3")),
            _ => None,
        }
    }
}
