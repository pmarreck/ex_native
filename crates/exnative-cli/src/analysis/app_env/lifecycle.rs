use super::{Analyzer, EnvKey, EnvOp, ExprKind, Type, TypedExpr};
use crate::analysis::Capability;
use crate::diagnostic::{Diagnostic, Span};

pub struct ApplicationLifecycle {
    pub app: String,
    pub index: usize,
    pub included: Vec<usize>,
    pub cells: Vec<usize>,
}

impl Analyzer<'_> {
    pub(super) fn application_lifecycle(
        &mut self,
        operation: EnvOp,
        app: String,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let load = matches!(operation, EnvOp::Load { .. });
        if load
            && self.project.applications.contains(&app)
            && !self.env_lifecycle.contains(&app)
            && !self.env.lifecycle.contains(&app)
        {
            let (ty, kind) = self.already_loaded(app.clone(), span);
            return self.controlled_lifecycle(&app, span, ty, kind);
        }
        let index = self.resource_index(&app).ok_or_else(|| {
            self.reject(
                "EXN-APP",
                format!(
                    "{} needs a bundled application resource for :{app}",
                    operation.name()
                ),
                span,
            )
        })?;
        if !load {
            self.mark_application_unload(index, span)?;
        }
        self.require_native_runtime_config(operation.name(), span)?;
        self.record_capability(
            Capability::APPLICATION_ENVIRONMENT_LIFECYCLE,
            operation.name(),
        );
        let reason = self.shapes.tuple(vec![Type::ATOM, Type::ATOM]);
        let failure = self.shapes.tuple(vec![Type::ATOM, reason]);
        let ty = self.shapes.union([Type::ATOM, failure]);
        let anchor = app.clone();
        self.controlled_lifecycle(
            &anchor,
            span,
            ty,
            ExprKind::EnvTransition {
                app,
                index,
                load,
                failure,
            },
        )
    }

    fn controlled_lifecycle(
        &mut self,
        app: &str,
        span: &Span,
        ty: Type,
        kind: ExprKind,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        if !self.uses_environment_controller() {
            return Ok((ty, kind));
        }
        let action = TypedExpr {
            id: format!("application.{app}.lifecycle"),
            span: span.clone(),
            ty,
            kind,
        };
        use super::EnvironmentOption::Literal;
        self.wrap_environment_call(action, Vec::new(), Literal(None), Literal(false), None)
    }

    fn mark_application_unload(&mut self, index: usize, span: &Span) -> Result<(), Diagnostic> {
        let resource = &self.project.application_specs[index];
        if !self.env.lifecycle.insert(resource.app.clone()) {
            return Ok(());
        }
        for included in &resource.included {
            let child = self.resource_index(included).ok_or_else(|| {
                self.reject(
                    "EXN-APP",
                    format!(
                        "application :{} includes unbundled application :{included}",
                        resource.app
                    ),
                    span,
                )
            })?;
            self.mark_application_unload(child, span)?;
        }
        Ok(())
    }

    fn resource_index(&self, app: &str) -> Option<usize> {
        self.project
            .application_specs
            .iter()
            .position(|spec| spec.app == app)
    }

    pub(in crate::analysis) fn application_lifecycle_specs(&self) -> Vec<ApplicationLifecycle> {
        self.project
            .application_specs
            .iter()
            .enumerate()
            .filter(|(_, spec)| self.env_lifecycle.contains(&spec.app))
            .map(|(index, spec)| ApplicationLifecycle {
                app: spec.app.clone(),
                index,
                included: spec
                    .included
                    .iter()
                    .map(|child| {
                        self.resource_index(child)
                            .expect("checked included application")
                    })
                    .collect(),
                cells: self
                    .env
                    .cells
                    .iter()
                    .enumerate()
                    .filter_map(|(index, cell)| match &cell.name {
                        EnvKey::Application(app, _) if app == &spec.app => Some(index),
                        _ => None,
                    })
                    .collect(),
            })
            .collect()
    }

    pub(in crate::analysis) fn guard_loaded_metadata(
        &mut self,
        app: &str,
        loaded: TypedExpr,
        unloaded: TypedExpr,
    ) -> (Type, ExprKind) {
        if !self.env_lifecycle.contains(app) {
            return (loaded.ty, loaded.kind);
        }
        let index = self
            .resource_index(app)
            .expect("unload validates the resource");
        let ty = self.shapes.union([loaded.ty, unloaded.ty]);
        (
            ty,
            ExprKind::EnvIfLoaded {
                index,
                loaded: Box::new(loaded),
                unloaded: Box::new(unloaded),
            },
        )
    }
}
