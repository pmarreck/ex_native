use super::{Analyzer, EnvKey, EnvOp, ExprKind, Type, TypedExpr};
use crate::analysis::Capability;
use crate::analysis::{FunctionId, Target};

mod deadline;
use crate::diagnostic::Diagnostic;
use crate::shapes::Shapes;
pub use deadline::EnvironmentFailures;
use deadline::oversized_or_selected;

pub struct EnvironmentCall {
    pub arguments: Vec<TypedExpr>,
    pub action: Box<TypedExpr>,
    pub queued: bool,
    pub deadline: EnvironmentOption<Option<u64>>,
    pub persistence: Option<Box<TypedExpr>>,
    pub failures: Option<Box<EnvironmentFailures>>,
}

pub enum EnvironmentOption<T> {
    Literal(T),
    Selected(Box<TypedExpr>),
}

impl<T> EnvironmentOption<T> {
    pub fn expression(&self) -> Option<&TypedExpr> {
        match self {
            Self::Literal(_) => None,
            Self::Selected(expr) => Some(expr),
        }
    }
}

#[derive(Clone, Copy)]
pub enum EnvironmentPersistence {
    Literal(bool),
    Selected,
}

pub(super) struct EnvironmentOptions {
    pub persistent: EnvironmentOption<bool>,
    pub timeout: EnvironmentOption<Option<u64>>,
    pub term: TypedExpr,
    pub raw_timeout: Option<EnvOp>,
}

impl EnvironmentOptions {
    pub(super) fn persistence(&self) -> EnvironmentPersistence {
        match self.persistent {
            EnvironmentOption::Literal(value) => EnvironmentPersistence::Literal(value),
            EnvironmentOption::Selected(_) => EnvironmentPersistence::Selected,
        }
    }

    pub(super) fn needs_scope(&self) -> bool {
        matches!(self.persistent, EnvironmentOption::Selected(_))
            || oversized_or_selected(&self.timeout)
    }
}

impl Analyzer<'_> {
    pub(super) fn uses_environment_controller(&self) -> bool {
        self.target == Target::Actor && (self.env_controller || self.env.controller)
    }

    fn use_environment_controller(&mut self, operation: &str) {
        self.record_capability(Capability::ACTOR_CONTEXT, operation);
        self.record_capability(Capability::APPLICATION_ENVIRONMENT_CONTROLLER, operation);
    }

    pub(super) fn control_application_environment(
        &mut self,
        operation: EnvOp,
        target: &TypedExpr,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        if self.target != Target::Actor || atom(target) != Some("application_controller") {
            return Err(self.reject(
                "EXN-APP",
                format!(
                    "{} requires the actor target and :application_controller",
                    operation.name()
                ),
                &target.span,
            ));
        }
        self.env.controller = true;
        self.use_environment_controller(operation.name());
        Ok((
            Type::ATOM,
            ExprKind::EnvironmentSuspend(operation == EnvOp::Suspend),
        ))
    }

    pub(super) fn application_environment_options(
        &mut self,
        operation: EnvOp,
        options: Option<TypedExpr>,
        anchor: &TypedExpr,
        arguments: &mut Vec<TypedExpr>,
    ) -> Result<EnvironmentOptions, Diagnostic> {
        let builder = RequestTerm(anchor);
        let raw_single = matches!(
            operation,
            EnvOp::Put { erlang: true, .. } | EnvOp::Delete { erlang: true, .. }
        );
        let raw_timeout = options.as_ref().and_then(|value| {
            (raw_single
                && self
                    .shapes
                    .alternatives(&value.ty)
                    .iter()
                    .all(|ty| matches!(ty, Type::Atom(_) | Type::Integer)))
            .then_some(operation)
        });
        let term = match options {
            Some(value) if raw_timeout.is_some() => {
                let tag = builder.atom(&mut self.shapes, "timeout");
                let timeout = builder.tuple(&mut self.shapes, "timeout.option", vec![tag, value]);
                builder.list(&mut self.shapes, "options", vec![timeout])
            }
            Some(value) => value,
            None => builder.list(&mut self.shapes, "options", Vec::new()),
        };
        if let Some((persistent, timeout)) = literal_options(&term) {
            if self.target == Target::Actor && timeout.is_some_and(|value| value.is_some()) {
                self.env.controller = true;
            }
            return Ok(EnvironmentOptions {
                persistent: EnvironmentOption::Literal(persistent),
                timeout: EnvironmentOption::Literal(timeout.unwrap_or(Some(5_000))),
                term,
                raw_timeout,
            });
        }

        let index = arguments.len();
        let reference = environment_argument(index, &term);
        let selected = |analysis: &mut Self, key, default| {
            let name = builder.atom(&mut analysis.shapes, key);
            let (ty, kind) = analysis.lower_call(
                FunctionId::new("proplists", "get_value", 3),
                None,
                vec![
                    name,
                    builder.node(
                        &format!("{key}.options"),
                        term.ty,
                        ExprKind::EnvironmentArgument {
                            index,
                            shared: true,
                        },
                    ),
                    default,
                ],
                &anchor.span,
            )?;
            Ok::<_, Diagnostic>(Box::new(builder.node(key, ty, kind)))
        };
        let timeout = selected(
            self,
            "timeout",
            builder.node("default_timeout", Type::Integer, ExprKind::Integer(5_000)),
        )?;
        let default = builder.atom(&mut self.shapes, "false");
        let persistent = selected(self, "persistent", default)?;
        if self.target == Target::Actor {
            self.env.controller = true;
        }
        arguments.push(term);
        Ok(EnvironmentOptions {
            persistent: EnvironmentOption::Selected(persistent),
            timeout: EnvironmentOption::Selected(timeout),
            term: reference,
            raw_timeout,
        })
    }

    pub(super) fn lower_environment_update(
        &mut self,
        operation: EnvOp,
        (cell, layout): (usize, Type),
        value: Option<TypedExpr>,
        options: Option<TypedExpr>,
        anchor: &TypedExpr,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let mut arguments: Vec<_> = value.into_iter().collect();
        let stores_value = !arguments.is_empty();
        let options =
            self.application_environment_options(operation, options, anchor, &mut arguments)?;
        let persistent = options.persistence();
        if !self.uses_environment_controller() && !options.needs_scope() {
            return Ok((
                Type::ATOM,
                ExprKind::EnvWrite {
                    cell,
                    layout,
                    value: arguments.pop().map(Box::new),
                    persistent,
                },
            ));
        }

        let EnvKey::Application(app, key) = &self.env.cells[cell].name else {
            unreachable!("an application write has an application cell");
        };
        let builder = RequestTerm(anchor);
        let tag = if stores_value { "set_env" } else { "unset_env" };
        let mut message = vec![
            builder.atom(&mut self.shapes, tag),
            builder.atom(&mut self.shapes, app),
            builder.atom(&mut self.shapes, key),
        ];
        let stored = stores_value.then(|| {
            message.push(environment_argument(0, &arguments[0]));
            Box::new(environment_argument(0, &arguments[0]))
        });
        message.push(options.term);
        let request = builder.tuple(&mut self.shapes, "command", message);
        self.wrap_environment_call(
            builder.node(
                "update",
                Type::ATOM,
                ExprKind::EnvWrite {
                    cell,
                    layout,
                    value: stored,
                    persistent,
                },
            ),
            arguments,
            options.timeout,
            options.persistent,
            Some((request, options.raw_timeout)),
        )
    }

    pub(super) fn wrap_environment_call(
        &mut self,
        action: TypedExpr,
        arguments: Vec<TypedExpr>,
        deadline: EnvironmentOption<Option<u64>>,
        persistence: EnvironmentOption<bool>,
        request: Option<(TypedExpr, Option<EnvOp>)>,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let queued = self.uses_environment_controller();
        if queued {
            self.use_environment_controller("application controller");
            for value in &arguments {
                self.require_sendable(value)?;
            }
        }
        let failures = request
            .map(|(request, raw)| {
                self.environment_failures(&action, request, raw, &deadline, arguments.len(), queued)
            })
            .transpose()?
            .flatten()
            .map(Box::new);
        let persistence = match persistence {
            EnvironmentOption::Literal(_) => None,
            EnvironmentOption::Selected(value) => Some(value),
        };
        Ok((
            action.ty,
            ExprKind::EnvironmentCall(Box::new(EnvironmentCall {
                arguments,
                action: Box::new(action),
                queued,
                deadline,
                persistence,
                failures,
            })),
        ))
    }
}

fn literal_options(term: &TypedExpr) -> Option<(bool, Option<Option<u64>>)> {
    let ExprKind::List { items, tail: None } = &term.kind else {
        return None;
    };
    let mut deadline = None;
    let mut persistent = None;
    for option in items {
        let ExprKind::Tuple(fields) = &option.kind else {
            return None;
        };
        let [key, value] = fields.as_slice() else {
            return None;
        };
        match atom(key)? {
            "persistent" => match atom(value)? {
                "true" | "false" => {
                    persistent.get_or_insert(atom(value) == Some("true"));
                }
                _ => return None,
            },
            "timeout" => {
                deadline.get_or_insert(timeout(value)?);
            }
            _ => return None,
        }
    }
    Some((persistent.unwrap_or(false), deadline))
}

pub(super) fn environment_argument(index: usize, source: &TypedExpr) -> TypedExpr {
    RequestTerm(source).node(
        "value",
        source.ty,
        ExprKind::EnvironmentArgument {
            index,
            shared: false,
        },
    )
}

fn atom(value: &TypedExpr) -> Option<&str> {
    match &value.kind {
        ExprKind::Atom(name) => Some(name),
        _ => None,
    }
}

fn timeout(value: &TypedExpr) -> Option<Option<u64>> {
    match &value.kind {
        ExprKind::Atom(name) if name == "infinity" => Some(None),
        ExprKind::Integer(value) => u64::try_from(*value).ok().map(Some),
        _ => None,
    }
}

pub(super) struct RequestTerm<'a>(pub &'a TypedExpr);

impl RequestTerm<'_> {
    pub fn node(&self, role: &str, ty: Type, kind: ExprKind) -> TypedExpr {
        TypedExpr {
            id: format!("{}.controller.{role}", self.0.id),
            span: self.0.span.clone(),
            ty,
            kind,
        }
    }

    pub fn atom(&self, shapes: &mut Shapes, name: &str) -> TypedExpr {
        self.node(name, shapes.atom(name), ExprKind::Atom(name.into()))
    }

    fn integer(&self, role: &str, value: i64) -> TypedExpr {
        self.node(role, Type::Integer, ExprKind::Integer(value))
    }

    pub fn tuple(&self, shapes: &mut Shapes, role: &str, items: Vec<TypedExpr>) -> TypedExpr {
        let ty = shapes.tuple(items.iter().map(|item| item.ty).collect());
        self.node(role, ty, ExprKind::Tuple(items))
    }

    fn list(&self, shapes: &mut Shapes, role: &str, items: Vec<TypedExpr>) -> TypedExpr {
        let element = (!items.is_empty()).then(|| shapes.union(items.iter().map(|item| item.ty)));
        let ty = shapes.list(element);
        self.node(role, ty, ExprKind::List { items, tail: None })
    }
}
