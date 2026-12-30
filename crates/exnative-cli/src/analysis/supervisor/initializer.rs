use super::{
    Analyzer, ChildArguments, ChildId, Diagnostic, ExprKind, FunctionId, Shape, Span, Type,
    TypedExpr,
};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

pub struct Initializer {
    pub argument: TypedExpr,
    pub call: TypedExpr,
    pub ignore: bool,
    pub ready: Option<Ready>,
    pub error: Type,
    pub missing_key: Option<Type>,
    pub field: Type,
    pub operation: &'static str,
}

pub struct Ready {
    pub result: Type,
    pub flags: Type,
    pub child: Option<Type>,
    pub factories: Vec<(Type, Range<usize>)>,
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
        let first = name.is_some();
        let (policy, name) = if let Some(registration) = name {
            (
                super::Policy {
                    otp_registration: true,
                    ..super::Policy::DEFAULT
                },
                Some(self.local_supervisor_name(registration)?),
            )
        } else if let Some(options) = options {
            self.supervisor_options(options, true)?
        } else {
            (super::Policy::DEFAULT, None)
        };
        let mut module = module;
        if let Some(atom) = self.literal_module(&module) {
            if !first || matches!(name.as_ref().map(|n| &n.kind), Some(ExprKind::Atom(_))) {
                return self.start_tree(atom, argument, name, policy, operation, span);
            }
            module.ty = self.shapes.atom(&atom);
        }

        // Erlang evaluates the registration first. Elixir evaluates
        // its name option last. Bind every operand once before init/1.
        let ty = module.ty;
        let index = usize::from(first);
        let mut inputs = vec![module, argument];
        if let Some(name) = name {
            inputs.insert(if first { 0 } else { 2 }, name);
        }
        self.select_server_module(
            ty,
            super::super::gen_server::Selector::Supervisor(index, span),
            inputs,
            |analyzer, atom, mut values| {
                values.remove(index);
                let argument = values.remove(index);
                analyzer.start_tree(atom, argument, values.pop(), policy, operation, span)
            },
        )
    }

    fn local_supervisor_name(&self, mut registration: TypedExpr) -> Result<TypedExpr, Diagnostic> {
        let unsupported = || {
            self.reject(
                "EXN-SUPERVISOR",
                "expected a local supervisor registration with an atom name",
                &registration.span,
            )
        };
        let Some(Shape::Tuple(fields)) = self.shapes.get(registration.ty) else {
            return Err(unsupported());
        };
        let [tag, name] = fields.as_slice() else {
            return Err(unsupported());
        };
        if self.shapes.singleton_atom(*tag) != Some("local") || !name.is_atom() {
            return Err(unsupported());
        }
        // Only discard the tuple construction when both fields are pure
        // literals. A helper can return the same shape with side effects.
        if let ExprKind::Tuple(fields) = &mut registration.kind
            && fields.iter().all(|f| matches!(f.kind, ExprKind::Atom(_)))
        {
            return Ok(fields.remove(1));
        }
        Ok(TypedExpr {
            id: format!("{}.name", registration.id),
            span: registration.span.clone(),
            ty: *name,
            kind: ExprKind::Project {
                projection: super::super::Projection::TupleElement(1),
                value: Box::new(registration),
            },
        })
    }

    fn start_tree(
        &mut self,
        module: String,
        argument: TypedExpr,
        name: Option<TypedExpr>,
        policy: super::Policy,
        operation: &'static str,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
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
                    factories: Vec::new(),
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
        let children = TypedExpr {
            id: format!("{}.init.children", argument.id),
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
        let missing_key = ready
            .as_ref()
            .and_then(|plan| plan.child)
            .and_then(|child| {
                self.shapes
                    .alternatives(&child)
                    .iter()
                    .any(|&layout| self.shapes.has_partial_fields(layout))
                    .then(|| self.shapes.tuple(vec![Type::ATOM, Type::ATOM]))
            });
        self.supervisor_plan(
            children,
            Some(Initializer {
                argument,
                call,
                ignore,
                ready,
                error,
                missing_key,
                field,
                operation,
            }),
            policy,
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
    // possible targets by arity, and its arguments from
    // the actual returned list when constructing the restart factory.
    pub(super) fn returned_children(
        &mut self,
        layout: Type,
        span: &Span,
    ) -> Result<Vec<super::SupervisorChild>, Diagnostic> {
        let unsupported = || {
            self.reject(
                "EXN-SUPERVISOR",
                "initializer needs a child map with an atom ID, known startup target and argument layout",
                span,
            )
        };
        let Some(Shape::Map(_, Some(fields))) = self.shapes.get(layout) else {
            return Err(unsupported());
        };
        if !fields.get("id").is_some_and(|ty| ty.is_atom()) {
            return Err(unsupported());
        }
        let mut policy = std::collections::BTreeMap::new();
        let mut integer_shutdown = false;
        for (key, ty) in fields {
            // OTP validates module metadata for release upgrades. It does
            // not participate in starting, restarting or stopping the child.
            if key == "modules" {
                if self.shapes.singleton_atom(*ty) == Some("dynamic")
                    || self
                        .shapes
                        .list_element(*ty)
                        .is_some_and(|item| item.is_none_or(Type::is_atom))
                {
                    continue;
                }
                return Err(self.reject(
                    "EXN-SUPERVISOR",
                    "child modules must be :dynamic or a list of atoms",
                    span,
                ));
            }
            if key == "shutdown" && matches!(ty, Type::Integer) {
                integer_shutdown = true;
                continue;
            }
            if key != "start" && key != "id" {
                let name = self.shapes.singleton_atom(*ty).ok_or_else(unsupported)?;
                policy.insert(key.as_str(), ExprKind::Atom(name.to_owned()));
            }
        }
        let mut policy = self.child_options(policy.iter().map(|(&k, v)| (k, v)).collect(), span)?;
        if integer_shutdown {
            policy.1 = super::ChildShutdown::FromSpec { wide: true };
        }
        let Some(Shape::Tuple(start)) = self
            .shapes
            .get(*fields.get("start").ok_or_else(unsupported)?)
        else {
            return Err(unsupported());
        };
        let [_, _, arguments] = start.as_slice() else {
            return Err(unsupported());
        };
        let targets = self
            .shapes
            .start_targets(fields["start"])
            .ok_or_else(unsupported)?;
        // A target carries its proven argument count even if joining
        // homogeneous lists erased their different prefix lengths.
        let mut groups = BTreeMap::new();
        for (module, name, arity) in targets {
            let target = FunctionId::new(&self.project.module_id(&module), &name, arity);
            if !self.definitions.get(&target).is_some_and(|def| {
                def.public && def.module_atom.as_deref().is_none_or(|atom| atom == module)
            }) {
                return Err(self.reject(
                    "EXN-SUPERVISOR",
                    format!("missing public child start {target}"),
                    span,
                ));
            }
            groups
                .entry(arity)
                .or_insert_with(BTreeSet::new)
                .insert((module, name));
        }
        let arguments = *arguments;
        let mut factories = Vec::new();
        for (arity, targets) in groups {
            let positions = match self.shapes.get(arguments) {
                Some(Shape::List(None)) if arity == 0 => Vec::new(),
                Some(Shape::List(Some(element))) => vec![*element; arity],
                Some(Shape::ListPrefix { facts, .. })
                    if facts.head.len() == arity && facts.rest.is_none() =>
                {
                    facts.head.clone()
                }
                _ => {
                    return Err(self.reject(
                        "EXN-SUPERVISOR",
                        "unknown child argument layout",
                        span,
                    ));
                }
            };
            let inputs = positions
                .into_iter()
                .enumerate()
                .map(|(index, ty)| TypedExpr {
                    id: format!("returned.{arity}.{index}"),
                    span: span.clone(),
                    ty,
                    kind: ExprKind::SupervisorArgument(index),
                })
                .collect::<Vec<_>>();
            let args = if targets.len() > 1 {
                ChildArguments::ReturnedTargets(inputs)
            } else {
                inputs.into()
            };
            factories.push(self.module_starts(
                ChildId::Returned,
                policy,
                targets,
                args,
                &format!("returned.{arity}"),
                span,
            )?);
        }
        Ok(factories)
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
        value.ty = self.shapes.retain_start_targets(value.ty);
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
        if (initializer(id) || self.stack.iter().any(|frame| initializer(&frame.source)))
            && self.shapes.alternatives(&item).iter().all(|&item| {
                // A list held in a variable still names the callbacks
                // invoked by Supervisor.init_child. Preserve the receiver
                // across Enum.map without replaying argument expressions.
                if self.shapes.singleton_atom(item).is_some() {
                    return true;
                }
                if let Some(Shape::Tuple(fields)) = self.shapes.get(item)
                    && let [module, _] = fields.as_slice()
                {
                    return self.shapes.singleton_atom(*module).is_some();
                }
                let Some(Shape::Map(_, Some(fields))) = self.shapes.get(item) else {
                    return false;
                };
                let Some(Shape::Tuple(start)) = fields
                    .get("start")
                    .and_then(|&field| self.shapes.get(field))
                else {
                    return false;
                };
                let [_, _, arguments] = start.as_slice() else {
                    return false;
                };
                fields.contains_key("id")
                    && self.shapes.start_targets(fields["start"]).is_some()
                    && self.shapes.list_element(*arguments).is_some()
            })
        {
            return ty;
        }
        self.shapes.parameter(ty)
    }
}
