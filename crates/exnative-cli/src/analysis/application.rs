use crate::analysis::Capability;
mod metadata;
mod startup;

use super::supervisor::SupervisorChild;
use super::{Analyzer, ExprKind, Target, Type, TypedExpr};
use crate::analysis::CanonicalTypes;
use crate::diagnostic::{Diagnostic, Span};
use crate::shapes::Shape;
use crate::wire::ApplicationSpec;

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
    ErlangCurrentOwner,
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
            Self::ErlangCurrentOwner => "application.get_application/0",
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

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum StartCall {
    Start,
    Ensure,
    Dependencies,
}

impl StartCall {
    pub(super) fn resolve(name: &str) -> Self {
        match name {
            "start" => Self::Start,
            "ensure_started" => Self::Ensure,
            "ensure_all_started" => Self::Dependencies,
            _ => unreachable!("resolved application startup operation"),
        }
    }

    pub(super) fn name(self, arity: usize, erlang: bool) -> &'static str {
        match (self, arity, erlang) {
            (Self::Start, 1, false) => "Application.start/1",
            (Self::Start, 2, false) => "Application.start/2",
            (Self::Start, 1, true) => "application.start/1",
            (Self::Start, 2, true) => "application.start/2",
            (Self::Ensure, 1, false) => "Application.ensure_started/1",
            (Self::Ensure, 2, false) => "Application.ensure_started/2",
            (Self::Ensure, 1, true) => "application.ensure_started/1",
            (Self::Ensure, 2, true) => "application.ensure_started/2",
            (Self::Dependencies, 1, false) => "Application.ensure_all_started/1",
            (Self::Dependencies, 2, false) => "Application.ensure_all_started/2",
            (Self::Dependencies, 1, true) => "application.ensure_all_started/1",
            (Self::Dependencies, 2, true) => "application.ensure_all_started/2",
            (Self::Dependencies, 3, true) => "application.ensure_all_started/3",
            _ => unreachable!("resolved application startup arity"),
        }
    }
}

pub struct ApplicationPlan {
    pub applications: Vec<ApplicationTree>,
    pub mode: ApplicationMode,
    pub concurrent: bool,
    pub exit_message: Type,
    pub down_message: Type,
    pub start_errors: CanonicalTypes,
    pub start_reason: Type,
    pub exited: Type,
    pub success: Type,
    pub failure: Type,
    pub callback_error: Type,
    pub start_status: Option<Type>,
    pub already_started: Option<String>,
}

pub struct ApplicationTree {
    pub app: String,
    pub load_before: Vec<String>,
    pub required_running: Vec<String>,
    pub callback: Option<ApplicationCallback>,
}

pub struct ApplicationCallback {
    pub module: String,
    pub tree: SupervisorChild,
    pub shutdown: Vec<ApplicationStateCase>,
}

pub struct ApplicationStateCase {
    pub initial: Option<Type>,
    pub state: Type,
    pub prepared: Type,
    pub thrown: Option<Type>,
    pub prepare: Option<TypedExpr>,
    pub stop: Option<TypedExpr>,
}

impl Analyzer<'_> {
    pub(super) fn application_metadata(
        &mut self,
        query: MetadataQuery,
        arguments: Vec<TypedExpr>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let owner = query == MetadataQuery::ErlangCurrentOwner
            || (query == MetadataQuery::ErlangOwner
                && matches!(arguments.as_slice(), [arg] if matches!(self.shapes.get(arg.ty), Some(Shape::ActorPid))));
        if owner {
            if self.target == Target::Native {
                return Ok((
                    self.shapes.atom("undefined"),
                    ExprKind::Atom("undefined".into()),
                ));
            }
            self.record_capability(Capability::APPLICATION_START, query.name());
            let found = self.shapes.tuple(vec![Type::ATOM, Type::ATOM]);
            let result = self
                .shapes
                .union_with_tags([(Type::ATOM, None), (found, Some("ok"))]);
            return Ok((
                result,
                ExprKind::ApplicationProcessOwner {
                    value: arguments.into_iter().next().map(Box::new),
                    found,
                },
            ));
        }
        if let [value, tail @ ..] = arguments.as_slice()
            && value.ty.is_atom()
            && !matches!(value.kind, ExprKind::Atom(_))
            && tail
                .iter()
                .all(|argument| matches!(argument.kind, ExprKind::Atom(_)))
        {
            return self.runtime_application_metadata(query, arguments, span);
        }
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
        let atom = |shapes: &mut crate::shapes::Shapes, id, name: String| TypedExpr {
            id,
            span: span.clone(),
            ty: shapes.atom(&name),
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
                        atom(
                            &mut self.shapes,
                            format!("{module}.application"),
                            spec.app.clone(),
                        )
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
                    let absent = if query.erlang() { "undefined" } else { "nil" };
                    return Ok((self.shapes.atom(absent), ExprKind::Atom(absent.into())));
                };
                selected = Some(spec.app.as_str());
                let mut entries = Vec::with_capacity(METADATA_KEYS.len());
                for &key in METADATA_KEYS {
                    if key == "env" && !query.erlang() {
                        continue;
                    }
                    if let Some(value) = self.application_property(spec, key, query, span)? {
                        let key_expr =
                            atom(&mut self.shapes, format!("{app}.{key}.name"), key.into());
                        entries.push(TypedExpr {
                            id: format!("{app}.{key}.entry"),
                            span: span.clone(),
                            ty: self.shapes.tuple(vec![key_expr.ty, value.ty]),
                            kind: ExprKind::Tuple(vec![key_expr, value]),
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
        let missing = {
            atom(
                &mut self.shapes,
                "application.metadata.absent".into(),
                if erlang { "undefined" } else { "nil" }.into(),
            )
        };
        let (ty, kind) = match value {
            Some(value) if erlang => {
                let tag = atom(&mut self.shapes, format!("{}.ok", value.id), "ok".into());
                (
                    self.shapes.tuple(vec![tag.ty, value.ty]),
                    ExprKind::Tuple(vec![tag, value]),
                )
            }
            Some(value) => (value.ty, value.kind),
            None => return Ok((missing.ty, missing.kind)),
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
        Ok(self.guard_loaded_metadata(app, present, missing))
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

    pub(super) fn stop_application(
        &mut self,
        app: TypedExpr,
        operation: &str,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let ExprKind::Atom(app_name) = app.kind else {
            return Err(self.reject("EXN-APP", "expected a literal application name", &app.span));
        };
        if native_runtime_application(&app_name) {
            return Err(self.reject(
                "EXN-APP",
                "cannot stop a native runtime application",
                &app.span,
            ));
        }
        self.record_capability(Capability::APPLICATION_START, operation);
        let reason = self.shapes.tuple(vec![Type::ATOM, Type::ATOM]);
        let not_started = self.shapes.tuple(vec![Type::ATOM, reason]);
        let ty = self
            .shapes
            .union_with_tags([(Type::ATOM, None), (not_started, Some("error"))]);
        Ok((
            ty,
            ExprKind::ApplicationStop {
                app: app_name,
                not_started,
            },
        ))
    }
}

fn native_runtime_application(app: &str) -> bool {
    matches!(app, "kernel" | "stdlib" | "elixir")
}
