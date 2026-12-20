use super::{Analyzer, Diagnostic, ExprKind, FunctionId, Shape, Span, Type, TypedExpr};

pub struct Initializer {
    pub argument: TypedExpr,
    pub call: TypedExpr,
    pub ignore: bool,
    pub ready: Option<Ready>,
    pub error: Type,
    pub field: Type,
    pub operation: &'static str,
}

pub struct Ready {
    pub result: Type,
    pub flags: Type,
    pub child: Option<Type>,
}

impl Analyzer<'_> {
    pub(in crate::analysis) fn module_supervisor_start(
        &mut self,
        module: TypedExpr,
        argument: TypedExpr,
        options: Option<TypedExpr>,
        name: Option<TypedExpr>,
        operation: &'static str,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        // Erlang puts the registration before the callback and input.
        // Permit only literal local atoms here so evaluation order is unchanged.
        let name = if let Some(registration) = name {
            let unsupported = || {
                self.reject(
                    "EXN-SUPERVISOR",
                    "expected a literal local supervisor registration",
                    &registration.span,
                )
            };
            let ExprKind::Tuple(fields) = registration.kind else {
                return Err(unsupported());
            };
            let Ok([kind, value]) = <[TypedExpr; 2]>::try_from(fields) else {
                return Err(unsupported());
            };
            if !matches!(kind.kind,ExprKind::Atom(tag) if tag=="local")
                || !matches!(&value.kind,ExprKind::Atom(name) if name!="nil")
            {
                return Err(unsupported());
            }
            Some(value)
        } else {
            None
        };
        let module = self.literal_module(&module).ok_or_else(|| {
            self.reject(
                "EXN-SUPERVISOR",
                "expected a supervisor callback module",
                span,
            )
        })?;
        let init = FunctionId::new(&self.project.module_id(&module), "init", 1);
        if !self
            .definitions
            .get(&init)
            .is_some_and(|f| f.public && f.module_atom.as_ref().is_none_or(|name| *name == module))
        {
            return Err(self.reject(
                "EXN-SUPERVISOR",
                "missing public supervisor initializer",
                span,
            ));
        }
        self.require_sendable(&argument)?;
        let input = TypedExpr {
            id: format!("{}.init.input", argument.id),
            span: argument.span.clone(),
            ty: argument.ty,
            kind: ExprKind::ActorCallback,
        };
        let (target, ty) = self.visit(&init, std::slice::from_ref(&input), span)?;
        let mut ignore = false;
        let mut ready = None;
        for &result in self.shapes.alternatives(&ty) {
            if self.shapes.singleton_atom(result) == Some("ignore") {
                ignore = true;
            } else if ready.is_none()
                && let Some((flags, children)) = self.initializer_result(result)
            {
                let child = self
                    .shapes
                    .list_element(children)
                    .expect("known child list");
                ready = Some(Ready {
                    result,
                    flags,
                    child,
                });
            } else {
                return Err(self.reject(
                    "EXN-SUPERVISOR",
                    "expected :ignore or a single supervisor plan in {:ok, {flags, children}}",
                    span,
                ));
            }
        }
        let call = TypedExpr {
            id: format!("{}.init", argument.id),
            span: span.clone(),
            ty,
            kind: ExprKind::Call(target, vec![input]),
        };
        let list = self.shapes.list(None);
        let empty = |label: &str| TypedExpr {
            id: format!("{}.init.{label}", argument.id),
            span: span.clone(),
            ty: list,
            kind: ExprKind::List {
                items: vec![],
                tail: None,
            },
        };
        let field = self.shapes.union([Type::ATOM, Type::Integer]);
        let invalid = self.shapes.tuple(vec![Type::ATOM, field]);
        let error = self.shapes.tuple(vec![Type::ATOM, invalid]);
        self.supervisor_plan(
            empty("children"),
            options.unwrap_or_else(|| empty("options")),
            Some(Initializer {
                argument,
                call,
                ignore,
                ready,
                error,
                field,
                operation,
            }),
            name,
        )
    }
}

impl Analyzer<'_> {
    fn initializer_result(&self, result: Type) -> Option<(Type, Type)> {
        let Some(Shape::Tuple(pair)) = self.shapes.get(result) else {
            return None;
        };
        let [tag, config] = pair.as_slice() else {
            return None;
        };
        if self.shapes.singleton_atom(*tag) != Some("ok") {
            return None;
        }
        let Some(Shape::Tuple(fields)) = self.shapes.get(*config) else {
            return None;
        };
        let [flags, children] = fields.as_slice() else {
            return None;
        };
        if matches!(self.shapes.get(*flags), Some(Shape::Map(None, _))) {
            self.shapes.list_element(*children)?;
            return Some((*flags, *children));
        }
        let Some(Shape::Map(_, Some(keys))) = self.shapes.get(*flags) else {
            return None;
        };
        // Keyword.get can return any representation in the option list.
        // Keep all supported values for the OTP validation error at runtime.
        for name in ["strategy", "intensity", "period", "auto_shutdown"] {
            let Some(value) = keys.get(name) else {
                continue;
            };
            if !self
                .shapes
                .alternatives(value)
                .iter()
                .all(|&ty| ty.is_atom() || matches!(ty, Type::Integer))
            {
                return None;
            }
        }
        self.shapes.list_element(*children)?;
        Some((*flags, *children))
    }

    // A returned child specification is already evaluated. Read its
    // concrete target from singleton facts, and its arguments from
    // the actual returned list when constructing the restart factory.
    pub(super) fn returned_child(
        &mut self,
        layout: Type,
        span: &Span,
    ) -> Result<super::SupervisorChild, Diagnostic> {
        let unsupported = || {
            self.reject(
                "EXN-SUPERVISOR",
                "initializer needs a child map with a known ID, startup target and argument layout",
                span,
            )
        };
        let Some(Shape::Map(_, Some(fields))) = self.shapes.get(layout) else {
            return Err(unsupported());
        };
        let mut policy = std::collections::BTreeMap::new();
        for (key, ty) in fields {
            if key != "start" {
                let name = self.shapes.singleton_atom(*ty).ok_or_else(unsupported)?;
                policy.insert(key.as_str(), ExprKind::Atom(name.to_owned()));
            }
        }
        let (id, policy) =
            self.child_policy(policy.iter().map(|(&k, v)| (k, v)).collect(), span)?;
        let Some(Shape::Tuple(start)) = self
            .shapes
            .get(*fields.get("start").ok_or_else(unsupported)?)
        else {
            return Err(unsupported());
        };
        let [module, function, arguments] = start.as_slice() else {
            return Err(unsupported());
        };
        let module = self
            .shapes
            .singleton_atom(*module)
            .ok_or_else(unsupported)?;
        let name = self
            .shapes
            .singleton_atom(*function)
            .ok_or_else(unsupported)?;
        let positions = match self.shapes.get(*arguments) {
            Some(Shape::List(None)) => &[][..],
            Some(Shape::ListPrefix { facts, .. }) if facts.rest.is_none() => facts.head.as_slice(),
            _ => return Err(unsupported()),
        };
        let target = FunctionId::new(&self.project.module_id(module), name, positions.len());
        if !self.definitions.get(&target).is_some_and(|def| {
            def.public && def.module_atom.as_deref().is_none_or(|name| name == module)
        }) {
            return Err(self.reject(
                "EXN-SUPERVISOR",
                format!("missing public child start {target}"),
                span,
            ));
        }
        let inputs = positions
            .iter()
            .enumerate()
            .map(|(index, &ty)| TypedExpr {
                id: format!("{target}.returned.{index}"),
                span: span.clone(),
                ty,
                kind: ExprKind::SupervisorArgument(index),
            })
            .collect::<Vec<_>>();
        self.plan_child(id, policy, target, inputs, "returned", span)
    }
}

impl Analyzer<'_> {
    pub(in crate::analysis) fn retain_start_arity(
        &mut self,
        caller: &FunctionId,
        value: &mut TypedExpr,
    ) {
        let ExprKind::Tuple(items) = &mut value.kind else {
            return;
        };
        let [_, _, arguments] = items.as_mut_slice() else {
            return;
        };
        let ExprKind::List {
            items: inputs,
            tail: None,
        } = &arguments.kind
        else {
            return;
        };
        let args = self
            .shapes
            .fixed_arguments(arguments.ty, inputs.iter().map(|input| input.ty).collect());
        if args.canonical_key() != arguments.ty.canonical_key() {
            arguments.ty = args;
            value.ty = self.tuple_literal_layout(caller, items);
        }
    }
}

impl Analyzer<'_> {
    // Supervisor.init passes child maps through Enum.map and init_child.
    // A start target affects code generation. Include the spec in the
    // instance key instead of caching the first target by storage layout.
    // This is runtime atom identity, independent of source alias evidence.
    pub(in crate::analysis) fn call_parameter(&mut self, id: &FunctionId, ty: Type) -> Type {
        let initializer =
            |id: &FunctionId| id.module == "Supervisor" && id.name == "init" && id.arity == 2;
        let item = self.shapes.list_element(ty).flatten().unwrap_or(ty);
        if let Some(Shape::Map(_, Some(fields))) = self.shapes.get(item)
            && fields.contains_key("id")
            && let Some(Shape::Tuple(start)) = fields
                .get("start")
                .and_then(|&field| self.shapes.get(field))
            && let [module, function, arguments] = start.as_slice()
            && self.shapes.singleton_atom(*module).is_some()
            && self.shapes.singleton_atom(*function).is_some()
            && self.shapes.list_element(*arguments).is_some()
            && (initializer(id) || self.stack.iter().any(|frame| initializer(&frame.source)))
        {
            return ty;
        }
        self.shapes.parameter(ty)
    }
}
