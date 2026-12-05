use super::supervisor::{ChildRestart, ChildShutdown, SupervisorChild};
use super::{Analyzer, ExprKind, FunctionId, TransferKind, Type, TypedExpr};
use crate::diagnostic::{Diagnostic, Span};
use crate::wire::ApplicationSpec;
use std::collections::BTreeSet;

// application_controller returns the fields in this order, with the live environment.
const METADATA_KEYS: &[&str] = &[
    "description",
    "id",
    "vsn",
    "modules",
    "maxP",
    "maxT",
    "registered",
    "included_applications",
    "optional_applications",
    "applications",
    "env",
    "mod",
    "start_phases",
];

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum MetadataQuery {
    Spec,
    AllSpec,
    Owner,
    ErlangSpec,
    ErlangAllSpec,
    ErlangOwner,
}

impl MetadataQuery {
    pub fn name(self) -> &'static str {
        match self {
            Self::Spec => "Application.spec/2",
            Self::AllSpec => "Application.spec/1",
            Self::Owner => "Application.get_application/1",
            Self::ErlangSpec => "application.get_key/2",
            Self::ErlangAllSpec => "application.get_all_key/1",
            Self::ErlangOwner => "application.get_application/1",
        }
    }

    fn erlang(self) -> bool {
        matches!(
            self,
            Self::ErlangSpec | Self::ErlangAllSpec | Self::ErlangOwner
        )
    }
}

pub enum ApplicationMode {
    Temporary,
    Transient,
    Permanent,
}

pub struct ApplicationPlan {
    pub applications: Vec<ApplicationTree>,
    pub mode: ApplicationMode,
    pub exit_message: Type,
    pub down_message: Type,
    pub start_errors: BTreeSet<Type>,
    pub start_reason: Type,
    pub exited: Type,
    pub success: Type,
    pub failure: Type,
}

pub struct ApplicationTree {
    pub app: String,
    pub load_before: Vec<String>,
    pub callback: Option<ApplicationCallback>,
}

pub struct ApplicationCallback {
    pub module: String,
    pub tree: SupervisorChild,
}

impl Analyzer<'_> {
    pub(super) fn application_metadata(
        &mut self,
        query: MetadataQuery,
        arguments: Vec<TypedExpr>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let literal = |argument: &TypedExpr| match &argument.kind {
            ExprKind::Atom(name) => Ok(name.clone()),
            _ => Err(self.reject(
                "EXN-APP",
                format!(
                    "{} requires a literal atom for application metadata",
                    query.name()
                ),
                &argument.span,
            )),
        };
        let atom = |id, name| TypedExpr {
            id,
            span: span.clone(),
            ty: Type::Atom,
            kind: ExprKind::Atom(name),
        };
        let mut selected = None;
        let value = match (query, arguments.as_slice()) {
            (MetadataQuery::Owner | MetadataQuery::ErlangOwner, [module]) => {
                let module = literal(module)?;
                self.project
                    .application_specs
                    .iter()
                    .find(|spec| spec.modules.contains(&module))
                    .map(|spec| {
                        selected = Some(spec.app.as_str());
                        atom(format!("{module}.application"), spec.app.clone())
                    })
            }
            (MetadataQuery::Spec | MetadataQuery::ErlangSpec, [app, key]) => {
                let app = literal(app)?;
                let key = literal(key)?;
                if !query.erlang() && (key == "env" || !METADATA_KEYS.contains(&key.as_str())) {
                    return Err(self.reject(
                        "EXN-APP",
                        format!(
                            "{} does not support application metadata key :{key}",
                            query.name()
                        ),
                        span,
                    ));
                }
                match self
                    .project
                    .application_specs
                    .iter()
                    .find(|spec| spec.app == app)
                {
                    Some(spec) => {
                        selected = Some(spec.app.as_str());
                        self.application_property(spec, &key, query, span)?
                    }
                    None => None,
                }
            }
            (MetadataQuery::AllSpec | MetadataQuery::ErlangAllSpec, [app]) => {
                let app = literal(app)?;
                let Some(spec) = self
                    .project
                    .application_specs
                    .iter()
                    .find(|spec| spec.app == app && !spec.metadata.is_empty())
                else {
                    return Ok((
                        Type::Atom,
                        ExprKind::Atom(if query.erlang() { "undefined" } else { "nil" }.into()),
                    ));
                };
                selected = Some(spec.app.as_str());
                let mut entries = Vec::with_capacity(METADATA_KEYS.len());
                for &key in METADATA_KEYS {
                    if key == "env" && !query.erlang() {
                        continue;
                    }
                    if let Some(value) = self.application_property(spec, key, query, span)? {
                        entries.push(TypedExpr {
                            id: format!("{app}.{key}.entry"),
                            span: span.clone(),
                            ty: self.shapes.tuple(vec![Type::Atom, value.ty]),
                            kind: ExprKind::Tuple(vec![
                                atom(format!("{app}.{key}.name"), key.into()),
                                value,
                            ]),
                        });
                    }
                }
                let element = self.shapes.union(entries.iter().map(|value| value.ty));
                Some(TypedExpr {
                    id: format!("{app}.specification"),
                    span: span.clone(),
                    ty: self.shapes.list(Some(element)),
                    kind: ExprKind::List {
                        items: entries,
                        tail: None,
                    },
                })
            }
            _ => unreachable!("application metadata adapter arity"),
        };
        let erlang = query.erlang();
        let missing = || {
            atom(
                "application.metadata.absent".into(),
                if erlang { "undefined" } else { "nil" }.into(),
            )
        };
        let (ty, kind) = match value {
            Some(value) if erlang => (
                self.shapes.tuple(vec![Type::Atom, value.ty]),
                ExprKind::Tuple(vec![atom(format!("{}.ok", value.id), "ok".into()), value]),
            ),
            Some(value) => (value.ty, value.kind),
            None => return Ok((Type::Atom, missing().kind)),
        };
        let Some(app) = selected else {
            return Ok((ty, kind));
        };
        let present = TypedExpr {
            id: format!("application.{app}.metadata"),
            span: span.clone(),
            ty,
            kind,
        };
        Ok(self.guard_loaded_metadata(app, present, missing()))
    }

    fn application_property(
        &mut self,
        spec: &ApplicationSpec,
        key: &str,
        query: MetadataQuery,
        span: &Span,
    ) -> Result<Option<TypedExpr>, Diagnostic> {
        if key == "env" && !spec.metadata.is_empty() {
            return self
                .application_env_snapshot(&spec.app, query.name(), span)
                .map(Some);
        }
        let Some(value) = spec.metadata.get(key) else {
            return Ok(None);
        };
        let caller = self
            .stack
            .last()
            .expect("lowering source function")
            .instance
            .clone();
        self.expression(value, &caller, &[]).map(Some)
    }

    pub(super) fn ensure_all_started(
        &mut self,
        arguments: Vec<TypedExpr>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let [app, mode @ ..] = arguments.as_slice() else {
            unreachable!("application adapter arity")
        };
        let ExprKind::Atom(app) = &app.kind else {
            return Err(self.reject("EXN-APP", "expected a literal application name", &app.span));
        };
        let restart = match mode {
            [] => ApplicationMode::Temporary,
            [mode] => match &mode.kind {
                ExprKind::Atom(name) if name == "temporary" => ApplicationMode::Temporary,
                ExprKind::Atom(name) if name == "transient" => ApplicationMode::Transient,
                ExprKind::Atom(name) if name == "permanent" => ApplicationMode::Permanent,
                _ => {
                    return Err(self.reject(
                        "EXN-APP",
                        "expected a literal application restart type",
                        &mode.span,
                    ));
                }
            },
            _ => unreachable!("application adapter arity"),
        };
        let mut ordered = Vec::new();
        dependency_order(
            app,
            &self.project.application_specs,
            &mut BTreeSet::new(),
            &mut BTreeSet::new(),
            &mut ordered,
            &mut Vec::new(),
        )
        .map_err(|message| self.reject("EXN-APP", message, span))?;

        let mut applications = Vec::with_capacity(ordered.len());
        let mut start_errors = BTreeSet::new();
        let mut callback_arguments = vec![Type::Atom];
        for (spec, load_before) in ordered {
            let callback = spec
                .start
                .as_ref()
                .map(|start| {
                    let caller = self
                        .stack
                        .last()
                        .expect("lowering a source function")
                        .instance
                        .clone();
                    let arg = self.expression(&start.argument, &caller, &[])?;
                    callback_arguments.extend(self.shapes.alternatives(&arg.ty));
                    let kind = TypedExpr {
                        id: format!("{}.start_type", arg.id),
                        span: arg.span.clone(),
                        ty: Type::Atom,
                        kind: ExprKind::Atom("normal".into()),
                    };
                    let tree = self.plan_child(
                        spec.app.clone(),
                        (ChildRestart::Temporary, ChildShutdown::Graceful(None)),
                        FunctionId::new(&start.module, "start", 2),
                        vec![kind, arg],
                        &format!("{}.application_start", spec.app),
                        span,
                    )?;
                    self.supervisor_start_errors(&tree, &mut start_errors, span)?;
                    self.application_start_exits(&tree.start, &mut start_errors);
                    Ok(ApplicationCallback {
                        module: start.module.clone(),
                        tree,
                    })
                })
                .transpose()?;
            applications.push(ApplicationTree {
                app: spec.app.clone(),
                load_before: load_before.into_iter().map(str::to_owned).collect(),
                callback,
            });
        }

        self.observed_exits.extend(start_errors.iter().copied());
        let pid = self.shapes.actor_pid();
        let reference = self.shapes.actor_reference();
        let exit_message = self.observe_exit_message(pid);
        let down_message = self.observe_monitor_message(pid, reference);
        let started = self.shapes.list(Some(Type::Atom));
        let success = self.shapes.tuple(vec![Type::Atom, started]);
        let argument = self.shapes.union(callback_arguments);
        let args = self.shapes.list(Some(argument));
        let mfa = self.shapes.tuple(vec![Type::Atom, Type::Atom, args]);
        let start_reason = self
            .shapes
            .union(std::iter::once(Type::Atom).chain(start_errors.iter().copied()));
        let exited = self.shapes.tuple(vec![Type::Atom, start_reason]);
        let reason = self.shapes.union([start_reason, exited]);
        let failed = self.shapes.tuple(vec![reason, mfa]);
        let application = self.shapes.tuple(vec![Type::Atom, failed]);
        let failure = self.shapes.tuple(vec![Type::Atom, application]);
        self.record_capability(
            "application-start",
            if mode.is_empty() {
                "Application.ensure_all_started/1"
            } else {
                "Application.ensure_all_started/2"
            },
        );
        Ok((
            self.shapes
                .union_with_tags([(success, Some("ok")), (failure, Some("error"))]),
            ExprKind::ApplicationStart(Box::new(ApplicationPlan {
                applications,
                mode: restart,
                exit_message,
                down_message,
                start_errors,
                start_reason,
                exited,
                success,
                failure,
            })),
        ))
    }

    fn application_start_exits(&self, start: &TypedExpr, reasons: &mut BTreeSet<Type>) {
        let ExprKind::Call(target, _) = &start.kind else {
            unreachable!()
        };
        let mut pending = vec![target.clone()];
        let mut measured = BTreeSet::new();
        while let Some(target) = pending.pop() {
            if measured.insert(target.clone())
                && let Some(function) = self.lowered.get(&target)
            {
                function
                    .body
                    .walk(&mut |expression| match &expression.kind {
                        ExprKind::Transfer(TransferKind::Exit, reason, _) => {
                            reasons.extend(self.shapes.alternatives(&reason.ty).iter().copied());
                        }
                        ExprKind::Call(function, _) => pending.push(function.clone()),
                        _ => {}
                    });
            }
        }
    }
}

type OrderedApplication<'a> = (&'a ApplicationSpec, Vec<&'a str>);

fn dependency_order<'a>(
    app: &str,
    specs: &'a [ApplicationSpec],
    visiting: &mut BTreeSet<String>,
    visited: &mut BTreeSet<String>,
    ordered: &mut Vec<OrderedApplication<'a>>,
    pending_loads: &mut Vec<&'a str>,
) -> Result<(), String> {
    // Native runtime primitives are available at program startup.
    if matches!(app, "kernel" | "stdlib" | "elixir") || visited.contains(app) {
        return Ok(());
    }
    if !visiting.insert(app.to_owned()) {
        return Err(format!("cyclic application dependency :{app}"));
    }
    let spec = specs
        .iter()
        .find(|spec| spec.app == app)
        .ok_or_else(|| format!("missing .app specification for :{app}"))?;
    pending_loads.push(&spec.app);
    for dependency in &spec.dependencies {
        dependency_order(dependency, specs, visiting, visited, ordered, pending_loads)?;
    }
    visiting.remove(app);
    visited.insert(app.to_owned());
    // OTP makes resource data available on the way down and starts
    // callbacks on the way back up through the dependency graph.
    ordered.push((spec, std::mem::take(pending_loads)));
    Ok(())
}
