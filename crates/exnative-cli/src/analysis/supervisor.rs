use crate::analysis::Capability;
mod initializer;
pub use initializer::Initializer;
mod module_child;
mod targets;
use super::{Analyzer, ExprKind, FunctionId, Type, TypedExpr};
use crate::analysis::CanonicalTypes;
use crate::diagnostic::{Diagnostic, Span};
use crate::shapes::Shape;
use std::collections::{BTreeMap, BTreeSet};

/// Direct maps already contain the startup arguments. A callback produces
/// them as a list. Keep each position's type before the list widens it.
pub enum ChildArguments {
    Direct(Vec<TypedExpr>),
    // The returned map supplies both the arguments and a target pair.
    ReturnedTargets(Vec<TypedExpr>),
    Callback {
        input: Box<TypedExpr>,
        list: Box<TypedExpr>,
        positions: Vec<Type>,
        select_target: bool,
        #[cfg(feature = "independent")]
        sites: Vec<(Span, String)>,
    },
}

impl From<Vec<TypedExpr>> for ChildArguments {
    fn from(args: Vec<TypedExpr>) -> Self {
        Self::Direct(args)
    }
}

impl ChildArguments {
    pub fn returned_targets(&self) -> bool {
        matches!(self, Self::ReturnedTargets(_))
    }
    #[cfg(feature = "independent")]
    pub fn startup_sites(&self) -> &[(Span, String)] {
        match self {
            Self::Direct(_) | Self::ReturnedTargets(_) => &[],
            Self::Callback { sites, .. } => sites,
        }
    }

    pub fn inputs(&self) -> &[TypedExpr] {
        match self {
            Self::Direct(args) | Self::ReturnedTargets(args) => args,
            Self::Callback { input, .. } => std::slice::from_ref(input),
        }
    }

    pub fn callback(&self) -> Option<(&TypedExpr, &[Type], bool)> {
        match self {
            Self::Direct(_) | Self::ReturnedTargets(_) => None,
            Self::Callback {
                list,
                positions,
                select_target,
                ..
            } => Some((list, positions, *select_target)),
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = &TypedExpr> {
        self.inputs()
            .iter()
            .chain(self.callback().map(|(list, _, _)| list))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ChildRestart {
    FromSpec,
    Permanent,
    Transient,
    Temporary,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ChildShutdown {
    FromSpec { wide: bool },
    BrutalKill,
    Graceful(Option<u64>),
}

#[derive(Clone, Copy)]
pub enum SupervisorStrategy {
    OneForOne,
    OneForAll,
    RestForOne,
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum ChildId {
    Static(String),
    // Read from the actual map returned by init/1, before startup.
    Returned,
}

impl From<String> for ChildId {
    fn from(id: String) -> Self {
        Self::Static(id)
    }
}

pub struct SupervisorChild {
    pub id: ChildId,
    pub restart: ChildRestart,
    pub shutdown: ChildShutdown,
    pub arguments: ChildArguments,
    pub start: TypedExpr,
}

pub struct SupervisorPlan {
    pub initialize: Option<Initializer>,
    pub init_failure: Option<Type>,
    pub stops: Vec<super::ServerStop>,
    pub timeout: Option<ShutdownTimeout>,
    pub children: Vec<SupervisorChild>,
    pub name: Option<TypedExpr>,
    pub otp_registration: bool,
    pub strategy: SupervisorStrategy,
    pub max_restarts: usize,
    pub max_seconds: u64,
    pub exit_message: Type,
    pub down_message: Type,
    pub start_errors: CanonicalTypes,
    pub success: Type,
    pub failure: Type,
    pub already_started: Option<Type>,
}

#[derive(Clone, Copy)]
struct Policy {
    otp_registration: bool,
    strategy: SupervisorStrategy,
    max_restarts: usize,
    max_seconds: u64,
}

impl Policy {
    const DEFAULT: Self = Self {
        otp_registration: false,
        strategy: SupervisorStrategy::OneForOne,
        max_restarts: 3,
        max_seconds: 5,
    };
}

impl Analyzer<'_> {
    pub(super) fn supervisor_start(
        &mut self,
        children: TypedExpr,
        options: TypedExpr,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let (policy, name) = self.supervisor_options(options, false)?;
        self.supervisor_plan(children, None, policy, name)
    }

    fn supervisor_options(
        &self,
        options: TypedExpr,
        module: bool,
    ) -> Result<(Policy, Option<TypedExpr>), Diagnostic> {
        let mut registered_name = None;
        let mut strategy = module.then_some(Policy::DEFAULT.strategy);
        let mut max_restarts = Policy::DEFAULT.max_restarts;
        let mut max_seconds = Policy::DEFAULT.max_seconds;
        let invalid = |text: &'static str, span| self.reject("EXN-SUPERVISOR", text, span);
        let ExprKind::List { items, tail: None } = options.kind else {
            return Err(invalid(
                "supervision options must be a literal keyword list",
                &options.span,
            ));
        };
        let mut names = BTreeSet::new();
        for item in items {
            let ExprKind::Tuple(fields) = item.kind else {
                return Err(invalid("expected a supervisor option", &item.span));
            };
            let Ok([key, value]) = <[TypedExpr; 2]>::try_from(fields) else {
                return Err(invalid("expected a supervisor option pair", &item.span));
            };
            let ExprKind::Atom(name) = key.kind else {
                return Err(invalid("supervisor option names must be atoms", &key.span));
            };
            if !names.insert(name.clone()) {
                return Err(invalid("duplicate supervisor option", &key.span));
            }
            match (name.as_str(), &value.kind) {
                ("name", _) if value.ty.is_atom() => {
                    registered_name = Some(value);
                }
                ("strategy", ExprKind::Atom(name)) if !module => {
                    strategy = match name.as_str() {
                        "one_for_one" => Some(SupervisorStrategy::OneForOne),
                        "one_for_all" => Some(SupervisorStrategy::OneForAll),
                        "rest_for_one" => Some(SupervisorStrategy::RestForOne),
                        _ => return Err(invalid("unsupported supervisor strategy", &value.span)),
                    };
                }
                ("max_restarts", ExprKind::Integer(value)) if !module && *value >= 0 => {
                    max_restarts = usize::try_from(*value).expect("64-bit supervised target");
                }
                ("max_seconds", ExprKind::Integer(value)) if !module && *value > 0 => {
                    max_seconds = *value as u64;
                }
                _ => {
                    return Err(invalid(
                        "unsupported supervisor option or value",
                        &value.span,
                    ));
                }
            }
        }
        let strategy =
            strategy.ok_or_else(|| invalid("supervisor requires a strategy", &options.span))?;
        Ok((
            Policy {
                otp_registration: false,
                strategy,
                max_restarts,
                max_seconds,
            },
            registered_name,
        ))
    }

    fn supervisor_plan(
        &mut self,
        children: TypedExpr,
        mut initialize: Option<Initializer>,
        policy: Policy,
        registered_name: Option<TypedExpr>,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let Policy {
            otp_registration,
            strategy,
            max_restarts,
            max_seconds,
        } = policy;
        let invalid = |text: &'static str, span| self.reject("EXN-SUPERVISOR", text, span);
        let ExprKind::List { items, tail: None } = children.kind else {
            return Err(invalid(
                "native supervisor children require a literal list",
                &children.span,
            ));
        };
        let mut specifications = Vec::new();
        let mut ids = BTreeSet::new();
        let mut start_errors = CanonicalTypes::default();
        if let Some(init) = &mut initialize
            && let Some(ready) = &mut init.ready
            && let Some(layout) = ready.child
        {
            // A list of one PID and a list of two PIDs share storage.
            // Keep the factory range for each variant in analysis order.
            for layout in self.shapes.alternatives(&layout).to_vec() {
                let first = specifications.len();
                for spec in self.returned_children(layout, &init.call.span)? {
                    self.supervisor_start_errors(&spec, &mut start_errors, &init.call.span)?;
                    specifications.push(spec);
                }
                ready.factories.push((layout, first..specifications.len()));
            }
        }
        for child in items {
            let start_span = child.span.clone();
            let specification = self.supervisor_child(child)?;
            if !ids.insert(specification.id.clone()) {
                return Err(self.reject("EXN-SUPERVISOR", "duplicate child ID", &start_span));
            }
            self.supervisor_start_errors(&specification, &mut start_errors, &start_span)?;
            specifications.push(specification);
        }
        let reason = self
            .shapes
            .union(std::iter::once(Type::ATOM).chain(start_errors.iter()));
        let detail = self.shapes.tuple(vec![Type::ATOM, Type::ATOM, reason]);
        let shutdown = self.shapes.tuple(vec![Type::ATOM, detail]);
        let failure = self.shapes.tuple(vec![Type::ATOM, shutdown]);
        let timeout = specifications
            .iter()
            .any(|child| child.shutdown.can_overflow())
            .then(|| {
                let (stack, location, file, _) = self.source_stack_layout(Type::Integer);
                let reason = self.shapes.tuple(vec![Type::ATOM, stack]);
                let result = self.shapes.tuple(vec![Type::ATOM, reason]);
                start_errors.insert(reason);
                ShutdownTimeout {
                    reason,
                    result,
                    location,
                    file,
                }
            });
        if let Some(init) = &initialize
            && init.ready.is_some()
        {
            start_errors.insert(init.error);
            if let Some(missing) = init.missing_key {
                start_errors.insert(missing);
            }
        }
        self.observed_exits.extend(start_errors.iter());
        let pid = self.shapes.actor_pid();
        let reference = self.shapes.actor_reference();
        let exit_message = self.observe_exit_message(pid);
        let down_message = self.observe_monitor_message(pid, reference);
        let success = self.shapes.tuple(vec![Type::ATOM, pid]);
        let already_started = registered_name.as_ref().map(|_| {
            let owner = self.shapes.union([Type::ATOM, pid]);
            let reason = self.shapes.tuple(vec![Type::ATOM, owner]);
            self.shapes.tuple(vec![Type::ATOM, reason])
        });
        let mut stops = Vec::new();
        for request in self.servers.previous.clone() {
            if matches!(
                request.kind,
                super::RequestKind::Stop | super::RequestKind::Terminate
            ) {
                let stop = self.server_stop_callback(request);
                self.observed_exits
                    .extend(self.shapes.alternatives(&stop.reason).iter().copied());
                stops.push(stop);
            }
        }
        self.record_capability(
            Capability::SUPERVISOR,
            initialize
                .as_ref()
                .map_or("Supervisor.start_link/2", |init| init.operation),
        );
        let ignored = initialize
            .as_ref()
            .filter(|init| init.ignore)
            .map(|_| (self.shapes.atom("ignore"), None));
        let init_failure = initialize
            .as_ref()
            .map(|_| self.shapes.tuple(vec![Type::ATOM, self.actor_exit]));
        Ok((
            self.shapes.union_with_tags(
                [(success, Some("ok")), (failure, Some("error"))]
                    .into_iter()
                    .chain(ignored)
                    .chain(init_failure.map(|ty| (ty, Some("error"))))
                    .chain(timeout.as_ref().map(|t| (t.result, Some("error"))))
                    .chain(already_started.map(|ty| (ty, Some("error")))),
            ),
            ExprKind::SupervisorStart(Box::new(SupervisorPlan {
                initialize,
                init_failure,
                stops,
                timeout,
                children: specifications,
                name: registered_name,
                otp_registration,
                strategy,
                max_restarts,
                max_seconds,
                exit_message,
                down_message,
                start_errors,
                success,
                failure,
                already_started,
            })),
        ))
    }

    pub(super) fn supervisor_start_errors(
        &self,
        child: &SupervisorChild,
        start_errors: &mut CanonicalTypes,
        span: &Span,
    ) -> Result<(), Diagnostic> {
        let ty = child.start.ty;
        for &member in self.shapes.alternatives(&ty) {
            match self.shapes.get(member) {
                None if member.is_atom() => {}
                Some(Shape::Tuple(fields))
                    if fields.len() >= 2 && fields.len() <= 3 && fields[0].is_atom() =>
                {
                    if !matches!(self.shapes.get(fields[1]), Some(Shape::ActorPid)) {
                        if fields.len() != 2 || !self.shapes.is_sendable(fields[1]) {
                            return Err(self.reject(
                                "EXN-SUPERVISOR",
                                "invalid native child startup result",
                                span,
                            ));
                        }
                        start_errors.extend(self.shapes.alternatives(&fields[1]).iter().copied());
                    }
                }
                _ => {
                    return Err(self.reject(
                        "EXN-SUPERVISOR",
                        "child startup requires {:ok, pid}, {:error, reason}, or :ignore",
                        span,
                    ));
                }
            }
        }
        Ok(())
    }

    fn child_policy(
        &self,
        mut spec: BTreeMap<&str, &ExprKind>,
        span: &Span,
    ) -> Result<(String, (ChildRestart, ChildShutdown)), Diagnostic> {
        let invalid = |text: &'static str| Diagnostic::error("EXN-SUPERVISOR", text).at(span);
        let Some(ExprKind::Atom(id)) = spec.remove("id") else {
            return Err(self.with_path(invalid("native child ID must be a literal atom")));
        };
        Ok((id.clone(), self.child_options(spec, span)?))
    }

    fn child_options(
        &self,
        mut spec: BTreeMap<&str, &ExprKind>,
        span: &Span,
    ) -> Result<(ChildRestart, ChildShutdown), Diagnostic> {
        let invalid = |text: &'static str| Diagnostic::error("EXN-SUPERVISOR", text).at(span);
        let restart = match spec.remove("restart") {
            None => ChildRestart::Permanent,
            Some(ExprKind::Atom(name)) if name == "permanent" => ChildRestart::Permanent,
            Some(ExprKind::Atom(name)) if name == "transient" => ChildRestart::Transient,
            Some(ExprKind::Atom(name)) if name == "temporary" => ChildRestart::Temporary,
            _ => return Err(self.with_path(invalid("unsupported child restart policy"))),
        };
        let default_grace = match spec.remove("type") {
            None => Some(5_000),
            Some(ExprKind::Atom(name)) if name == "worker" => Some(5_000),
            Some(ExprKind::Atom(name)) if name == "supervisor" => None,
            _ => return Err(self.with_path(invalid("unsupported supervisor child type"))),
        };
        let shutdown = match spec.remove("shutdown") {
            None => ChildShutdown::Graceful(default_grace),
            Some(ExprKind::Integer(wait)) if *wait >= 0 => {
                ChildShutdown::Graceful(Some(*wait as u64))
            }
            Some(ExprKind::Atom(name)) if name == "infinity" => ChildShutdown::Graceful(None),
            Some(ExprKind::Atom(name)) if name == "brutal_kill" => ChildShutdown::BrutalKill,
            _ => return Err(self.with_path(invalid("unsupported child shutdown policy"))),
        };
        if !spec.is_empty() {
            return Err(self.with_path(invalid("unsupported supervisor child specification key")));
        }
        Ok((restart, shutdown))
    }

    fn supervisor_child(&mut self, child: TypedExpr) -> Result<SupervisorChild, Diagnostic> {
        let ExprKind::Map(entries) = child.kind else {
            return self.module_child(child);
        };
        let invalid =
            |text: &'static str| Diagnostic::error("EXN-SUPERVISOR", text).at(&child.span);
        let mut spec = BTreeMap::new();
        for (key, value) in &entries {
            let ExprKind::Atom(key) = &key.kind else {
                return Err(self.with_path(invalid("child specification keys must be atoms")));
            };
            if spec.insert(key.as_str(), &value.kind).is_some() {
                return Err(self.with_path(invalid("duplicate child specification key")));
            }
        }
        spec.remove("start");
        let (id, policy) = self.child_policy(spec, &child.span)?;
        let Some(ExprKind::Tuple(mfa)) = entries.into_iter().find_map(|(key, val)| {
            matches!(key.kind, ExprKind::Atom(key) if key == "start").then_some(val.kind)
        }) else {
            return Err(self.with_path(invalid(
                "child startup requires a literal {module, function, args}",
            )));
        };
        let Ok([module, function, arguments]): Result<[TypedExpr; 3], _> = mfa.try_into() else {
            return Err(self.with_path(invalid("invalid child startup tuple arity")));
        };
        let (
            Some(module),
            Some(function),
            ExprKind::List {
                items: arguments,
                tail: None,
            },
        ) = (
            self.literal_module(&module),
            self.literal_module(&function),
            arguments.kind,
        )
        else {
            return Err(self.with_path(invalid(
                "child startup requires a literal module, function, and argument list",
            )));
        };
        let target = FunctionId::new(&self.project.module_id(&module), &function, arguments.len());
        self.plan_child(id, policy, target, arguments, &child.id, &child.span)
    }

    pub(super) fn plan_child(
        &mut self,
        id: impl Into<ChildId>,
        policy: (ChildRestart, ChildShutdown),
        target: FunctionId,
        arguments: impl Into<ChildArguments>,
        site: &str,
        span: &Span,
    ) -> Result<SupervisorChild, Diagnostic> {
        let arguments = arguments.into();
        let start = self.child_start(target, &arguments, site, span)?;
        Ok(SupervisorChild {
            id: id.into(),
            restart: policy.0,
            shutdown: policy.1,
            start,
            arguments,
        })
    }

    fn child_start(
        &mut self,
        target: FunctionId,
        arguments: &ChildArguments,
        site: &str,
        span: &Span,
    ) -> Result<TypedExpr, Diagnostic> {
        if !self
            .definitions
            .get(&target)
            .is_some_and(|target| target.public)
        {
            return Err(self.reject(
                "EXN-SUPERVISOR",
                "child startup requires a reachable public function",
                span,
            ));
        }
        let mut bindings = Vec::with_capacity(target.arity);
        for index in 0..target.arity {
            let (ty, at) = match arguments {
                ChildArguments::Direct(items) | ChildArguments::ReturnedTargets(items) => {
                    (items[index].ty, &items[index].span)
                }
                ChildArguments::Callback {
                    positions, list, ..
                } => (positions[index], &list.span),
            };
            let binding = TypedExpr {
                id: format!("{site}.argument.{index}"),
                span: at.clone(),
                ty,
                kind: ExprKind::SupervisorArgument(index),
            };
            self.require_sendable(&binding)?;
            bindings.push(binding);
        }
        let (target, ty) = self.visit(&target, &bindings, span)?;
        Ok(TypedExpr {
            id: format!("{site}.start"),
            span: span.clone(),
            ty,
            kind: ExprKind::Call(target, bindings),
        })
    }
}

impl ChildShutdown {
    fn can_overflow(self) -> bool {
        match self {
            Self::FromSpec { wide } => wide,
            Self::Graceful(Some(time)) => time > u64::from(u32::MAX),
            Self::Graceful(None) | Self::BrutalKill => false,
        }
    }
}

pub struct ShutdownTimeout {
    pub reason: Type,
    pub result: Type,
    pub location: Type,
    pub file: Type,
}
