use super::{
    Adapter, Analyzer, CaseClause, EtsCall, EtsOperation, ExprKind, FunctionId, MatchFailure,
    Shape, Type, TypedExpr,
};
use crate::diagnostic::{Diagnostic, Span};
use crate::shapes::Shapes;

impl Analyzer<'_> {
    pub(super) fn registry_select(
        &mut self,
        registry: TypedExpr,
        specification: TypedExpr,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let specification = self.group_registry_spec(specification)?;
        let registry_value = case_subject(&registry, 0);
        let spec_value = case_subject(&specification, 1);
        let helper = FunctionId::new("ExNative.Native.Registry", "projection_tables", 1);
        let (tables_type, tables_kind) =
            self.lower_call(helper, None, vec![registry_value], span)?;
        let tables = TypedExpr {
            id: format!("{}.registry-tables", registry.id),
            span: span.clone(),
            ty: tables_type,
            kind: tables_kind,
        };
        let projection = self.ets_row.and_then(|rows| {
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
            self.ets_projection_for(&specification, rows, true)
        });
        self.record_adapter(Adapter::Ets(EtsOperation::Select));
        for capability in [
            "ets",
            "ets-pattern",
            "ets-match-spec",
            "ets-select-projection",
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
        let unsupported = || {
            self.reject(
                "EXN-REGISTRY-UNSUPPORTED",
                "native Registry dispatch needs an arity-one function or a literal module, function, and argument list",
                &dispatcher.span,
            )
        };
        let ExprKind::Tuple(fields) = dispatcher.kind else {
            return Err(unsupported());
        };
        let Ok([module, function, arguments]) = <[TypedExpr; 3]>::try_from(fields) else {
            return Err(unsupported());
        };
        let (Some(module), Some(function)) =
            (self.literal_module(&module), self.literal_module(&function))
        else {
            return Err(unsupported());
        };
        let ExprKind::List { items, tail: None } = arguments.kind else {
            return Err(unsupported());
        };
        let module = module.strip_prefix("Elixir.").unwrap_or(&module);
        let target = FunctionId::new(module, &function, items.len() + 1);
        self.resolve_call(&target, true, &dispatcher.span)?;
        self.record_capability("registry-mfa-dispatch", "Registry.dispatch/3,4");
        let (ty, kind) = if items.is_empty() {
            (self.shapes.function(target, true), ExprKind::FunctionRef)
        } else {
            let captures = items.iter().map(|item| item.ty).collect();
            (
                self.shapes.bind_trailing_arguments(target, captures),
                ExprKind::Tuple(items),
            )
        };
        Ok(TypedExpr {
            ty,
            kind,
            ..dispatcher
        })
    }

    pub(super) fn registry_options(&self, options: &TypedExpr) -> Result<(), Diagnostic> {
        let unsupported = || {
            self.reject(
                "EXN-REGISTRY-UNSUPPORTED",
                "native Registry startup needs literal options with unique or duplicate keys, a name, and optional partitions, metadata, or atom listeners",
                &options.span,
            )
        };
        let ExprKind::List { items, tail: None } = &options.kind else {
            return Err(unsupported());
        };
        let mut supported_kind = None;
        for item in items {
            let ExprKind::Tuple(fields) = &item.kind else {
                return Err(unsupported());
            };
            let [key, value] = fields.as_slice() else {
                return Err(unsupported());
            };
            let ExprKind::Atom(key) = &key.kind else {
                return Err(unsupported());
            };
            match key.as_str() {
                "keys" => {
                    supported_kind.get_or_insert_with(|| registry_key_kind(value));
                }
                "name" | "partitions" => (),
                "meta" if registry_metadata(value) => (),
                "listeners" if registry_atom_list(value) => (),
                _ => return Err(unsupported()),
            }
        }
        (supported_kind == Some(true))
            .then_some(())
            .ok_or_else(unsupported)
    }
}

fn registry_key_kind(value: &TypedExpr) -> bool {
    match &value.kind {
        ExprKind::Atom(kind) => matches!(kind.as_str(), "unique" | "duplicate"),
        ExprKind::Tuple(fields) => matches!(
            fields.as_slice(),
            [kind, partition]
                if matches!(&kind.kind, ExprKind::Atom(name) if name == "duplicate")
                    && matches!(&partition.kind, ExprKind::Atom(name) if name == "pid" || name == "key")
        ),
        _ => false,
    }
}

fn registry_atom_list(value: &TypedExpr) -> bool {
    matches!(
        &value.kind,
        ExprKind::List { items, tail: None }
            if items.iter().all(|item| matches!(&item.kind, ExprKind::Atom(_)))
    )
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

fn registry_metadata(value: &TypedExpr) -> bool {
    let ExprKind::List { items, tail: None } = &value.kind else {
        return false;
    };
    items.iter().all(|item| {
        matches!(&item.kind, ExprKind::Tuple(fields)
            if matches!(fields.as_slice(), [key, _]
                if matches!(key.kind, ExprKind::Atom(_))))
    })
}
