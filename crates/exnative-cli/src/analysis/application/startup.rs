use super::{
    ApplicationCallback, ApplicationMode, ApplicationPlan, ApplicationStateCase, ApplicationTree,
    StartCall, native_runtime_application,
};
use crate::analysis::CanonicalTypes;
use crate::analysis::Capability;
use crate::analysis::supervisor::{ChildRestart, ChildShutdown};
use crate::analysis::{Analyzer, ExprKind, FunctionId, TransferKind, Type, TypedExpr};
use crate::diagnostic::{Diagnostic, Span};
use crate::shapes::Shape;
use crate::wire::ApplicationSpec;
use std::collections::BTreeSet;

impl Analyzer<'_> {
    pub(in crate::analysis) fn start_application(
        &mut self,
        arguments: Vec<TypedExpr>,
        call: StartCall,
        erlang: bool,
        operation: &str,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let [requested, options @ ..] = arguments.as_slice() else {
            unreachable!("application adapter arity")
        };
        let dependencies = call == StartCall::Dependencies;
        let apps = match &requested.kind {
            ExprKind::List { items, tail: None } if dependencies => items
                .iter()
                .map(|app| self.application_name(app))
                .collect::<Result<Vec<_>, _>>()?,
            _ => vec![self.application_name(requested)?],
        };
        let (restart, concurrent) =
            self.application_start_options(options, dependencies && !erlang)?;
        let mut ordered = Vec::new();
        if dependencies {
            let mut visited = BTreeSet::new();
            for app in apps.iter().copied() {
                dependency_order(
                    app,
                    &self.project.application_specs,
                    &mut BTreeSet::new(),
                    &mut visited,
                    &mut ordered,
                    &mut Vec::new(),
                )
                .map_err(|message| self.reject("EXN-APP", message, span))?;
            }
        } else if let [app] = apps.as_slice()
            && !native_runtime_application(app)
        {
            let spec = self
                .project
                .application_specs
                .iter()
                .find(|spec| spec.app == *app)
                .ok_or_else(|| {
                    self.reject(
                        "EXN-APP",
                        format!("missing .app specification for :{app}"),
                        span,
                    )
                })?;
            ordered.push((spec, vec![*app]));
        }

        let mut applications = Vec::with_capacity(ordered.len());
        let mut start_errors = CanonicalTypes::default();
        let mut callback_arguments = vec![Type::ATOM];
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
                        ty: self.shapes.atom("normal"),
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
                    let shutdown = self.application_shutdown(&start.module, &tree.start, span)?;
                    Ok(ApplicationCallback {
                        module: start.module.clone(),
                        tree,
                        shutdown,
                    })
                })
                .transpose()?;
            applications.push(ApplicationTree {
                app: spec.app.clone(),
                load_before: load_before.into_iter().map(str::to_owned).collect(),
                required_running: if dependencies && !concurrent {
                    Vec::new()
                } else {
                    spec.dependencies
                        .iter()
                        .filter(|dep| !native_runtime_application(dep))
                        .cloned()
                        .collect()
                },
                callback,
            });
        }

        self.observed_exits.extend(start_errors.iter());
        let pid = self.shapes.actor_pid();
        let reference = self.shapes.actor_reference();
        let exit_message = self.observe_exit_message(pid);
        let down_message = self.observe_monitor_message(pid, reference);
        let success = if call == StartCall::Dependencies {
            let started = self.shapes.list(Some(Type::ATOM));
            self.shapes.tuple(vec![Type::ATOM, started])
        } else {
            Type::ATOM
        };
        let argument = self.shapes.union(callback_arguments);
        let args = self.shapes.list(Some(argument));
        let mfa = self.shapes.tuple(vec![Type::ATOM, Type::ATOM, args]);
        let start_reason = self
            .shapes
            .union(std::iter::once(Type::ATOM).chain(start_errors.iter()));
        let exited = self.shapes.tuple(vec![Type::ATOM, start_reason]);
        let reason = self.shapes.union([start_reason, exited]);
        let callback_error = self.shapes.tuple(vec![reason, mfa]);
        let failure_reason = if call == StartCall::Dependencies {
            self.shapes.tuple(vec![Type::ATOM, callback_error])
        } else {
            callback_error
        };
        let failure = self.shapes.tuple(vec![Type::ATOM, failure_reason]);
        let start_status = (call != StartCall::Dependencies).then(|| {
            let reason = self.shapes.tuple(vec![Type::ATOM, Type::ATOM]);
            self.shapes.tuple(vec![Type::ATOM, reason])
        });
        let success_tag = (call == StartCall::Dependencies).then_some("ok");
        let result = self.shapes.union_with_tags(
            [(success, success_tag), (failure, Some("error"))]
                .into_iter()
                .chain(start_status.map(|status| (status, Some("error")))),
        );
        self.record_capability(Capability::APPLICATION_START, operation);
        Ok((
            result,
            ExprKind::ApplicationStart(Box::new(ApplicationPlan {
                applications,
                mode: restart,
                concurrent,
                exit_message,
                down_message,
                start_errors,
                start_reason,
                exited,
                success,
                failure,
                callback_error,
                start_status,
                already_started: (call == StartCall::Start).then(|| apps[0].to_owned()),
            })),
        ))
    }

    fn application_name<'a>(&self, value: &'a TypedExpr) -> Result<&'a str, Diagnostic> {
        match &value.kind {
            ExprKind::Atom(name) => Ok(name),
            _ => Err(self.reject(
                "EXN-APP",
                "expected a literal application name",
                &value.span,
            )),
        }
    }

    fn application_start_options(
        &self,
        options: &[TypedExpr],
        keywords: bool,
    ) -> Result<(ApplicationMode, bool), Diagnostic> {
        match options {
            [] => Ok((ApplicationMode::Temporary, false)),
            [option] => match &option.kind {
                ExprKind::List { items, tail: None } if keywords => {
                    self.application_start_keywords(items)
                }
                _ => Ok((self.application_restart_type(option)?, false)),
            },
            [restart, mode] => Ok((
                self.application_restart_type(restart)?,
                self.concurrent_startup(mode)?,
            )),
            _ => unreachable!("application adapter arity"),
        }
    }

    fn application_start_keywords(
        &self,
        items: &[TypedExpr],
    ) -> Result<(ApplicationMode, bool), Diagnostic> {
        let mut restart = ApplicationMode::Temporary;
        let mut concurrent = false;
        let mut seen = BTreeSet::new();
        for item in items {
            let ExprKind::Tuple(fields) = &item.kind else {
                return Err(self.reject("EXN-APP", "expected a startup option pair", &item.span));
            };
            let [key, value] = fields.as_slice() else {
                return Err(self.reject("EXN-APP", "expected a startup option pair", &item.span));
            };
            let name = self.application_name(key)?;
            if !seen.insert(name) {
                return Err(self.reject(
                    "EXN-APP",
                    format!("duplicate startup option :{name}"),
                    &key.span,
                ));
            }
            match name {
                "type" => restart = self.application_restart_type(value)?,
                "mode" => concurrent = self.concurrent_startup(value)?,
                _ => {
                    return Err(self.reject(
                        "EXN-APP",
                        format!("unknown startup option :{name}"),
                        &key.span,
                    ));
                }
            }
        }
        Ok((restart, concurrent))
    }

    fn concurrent_startup(&self, mode: &TypedExpr) -> Result<bool, Diagnostic> {
        match &mode.kind {
            ExprKind::Atom(value) if value == "serial" => Ok(false),
            ExprKind::Atom(value) if value == "concurrent" => Ok(true),
            _ => Err(self.reject(
                "EXN-APP",
                "expected a literal serial or concurrent application startup mode",
                &mode.span,
            )),
        }
    }

    fn application_restart_type(&self, value: &TypedExpr) -> Result<ApplicationMode, Diagnostic> {
        match &value.kind {
            ExprKind::Atom(name) if name == "temporary" => Ok(ApplicationMode::Temporary),
            ExprKind::Atom(name) if name == "transient" => Ok(ApplicationMode::Transient),
            ExprKind::Atom(name) if name == "permanent" => Ok(ApplicationMode::Permanent),
            _ => Err(self.reject(
                "EXN-APP",
                "expected a literal application restart type",
                &value.span,
            )),
        }
    }

    fn application_start_exits(&self, start: &TypedExpr, reasons: &mut CanonicalTypes) {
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

    fn application_shutdown(
        &mut self,
        module: &str,
        start: &TypedExpr,
        span: &Span,
    ) -> Result<Vec<ApplicationStateCase>, Diagnostic> {
        let prepare = FunctionId::new(module, "prep_stop", 1);
        let stop = FunctionId::new(module, "stop", 1);
        let exported = |target| self.definitions.get(target).is_some_and(|def| def.public);
        let (has_prepare, has_stop) = (exported(&prepare), exported(&stop));
        if !has_prepare && !has_stop {
            return Ok(Vec::new());
        }
        let initial_states: BTreeSet<_> = self
            .shapes
            .alternatives(&start.ty)
            .iter()
            .filter_map(|&ty| match self.shapes.get(ty) {
                Some(Shape::Tuple(fields))
                    if matches!(self.shapes.get(fields[1]), Some(Shape::ActorPid)) =>
                {
                    Some(fields.get(2).map(|ty| ty.canonical_key()))
                }
                _ => None,
            })
            .collect();
        let mut shutdown = Vec::with_capacity(initial_states.len());
        for initial in initial_states {
            let initial = initial.map(|key| key.ty());
            let state = initial.unwrap_or_else(|| self.shapes.list(None));
            let prepare = if has_prepare {
                Some(self.application_shutdown_call(&prepare, state, span)?)
            } else {
                None
            };
            let thrown = match &prepare {
                Some(prepare) => {
                    let effects = self.catch_effects(prepare)?;
                    self.caught_transfer(&effects, TransferKind::Throw)
                }
                None => None,
            };
            let prepared = prepare.as_ref().map_or(state, |prepare| {
                self.shapes
                    .union([state, prepare.ty].into_iter().chain(thrown))
            });
            let stop = if has_stop {
                Some(self.application_shutdown_call(&stop, prepared, span)?)
            } else {
                None
            };
            shutdown.push(ApplicationStateCase {
                initial,
                state,
                prepared,
                thrown,
                prepare,
                stop,
            });
        }
        Ok(shutdown)
    }

    fn application_shutdown_call(
        &mut self,
        target: &FunctionId,
        state: Type,
        span: &Span,
    ) -> Result<TypedExpr, Diagnostic> {
        let id = format!("{}.{}", target.module, target.name);
        let argument = TypedExpr {
            id: format!("{id}.state"),
            span: span.clone(),
            ty: state,
            kind: ExprKind::SupervisorArgument(0),
        };
        self.require_sendable(&argument)?;
        let (function, ty) = self.visit(target, std::slice::from_ref(&argument), span)?;
        Ok(TypedExpr {
            id,
            span: span.clone(),
            ty,
            kind: ExprKind::Call(function, vec![argument]),
        })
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
    if native_runtime_application(app) || visited.contains(app) {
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
