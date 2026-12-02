use super::supervisor::{ChildRestart, ChildShutdown, SupervisorChild};
use super::{Analyzer, ExprKind, FunctionId, TransferKind, Type, TypedExpr};
use crate::diagnostic::{Diagnostic, Span};
use crate::wire::ApplicationSpec;
use std::collections::BTreeSet;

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
    pub callback: Option<ApplicationCallback>,
}

pub struct ApplicationCallback {
    pub module: String,
    pub tree: SupervisorChild,
}

impl Analyzer<'_> {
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
        )
        .map_err(|message| self.reject("EXN-APP", message, span))?;

        let mut applications = Vec::with_capacity(ordered.len());
        let mut start_errors = BTreeSet::new();
        let mut callback_arguments = vec![Type::Atom];
        for spec in ordered {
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

fn dependency_order<'a>(
    app: &str,
    specs: &'a [ApplicationSpec],
    visiting: &mut BTreeSet<String>,
    visited: &mut BTreeSet<String>,
    ordered: &mut Vec<&'a ApplicationSpec>,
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
    for dependency in &spec.dependencies {
        dependency_order(dependency, specs, visiting, visited, ordered)?;
    }
    visiting.remove(app);
    visited.insert(app.to_owned());
    ordered.push(spec);
    Ok(())
}
