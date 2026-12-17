//! Application environment adapters for Mix projects.
//!
//! The frontend reports each project application's starting environment: its
//! .app defaults overridden by the loaded configuration. Every application
//! and key named by a reached call becomes a typed cell. A cell's storage
//! layout is the union of its configured value and every value a reached
//! environment write stores; the analysis driver refines these layouts
//! to a fixed point the same way it refines actor message layouts.

mod batch;
mod controller;
mod lifecycle;
mod read_keys;
mod read_parameters;
pub(super) use read_parameters::ReadParameters;
mod snapshot;

pub use controller::{
    EnvironmentCall, EnvironmentFailures, EnvironmentOption, EnvironmentPersistence,
};
pub use lifecycle::ApplicationLifecycle;

use super::dictionary::DictionaryKey;
use super::pattern::{CaseClause, MatchFailure};
use super::{Analyzer, ExprKind, RaiseKind, Type, TypedExpr};
use crate::diagnostic::{Diagnostic, Span};
use std::collections::{BTreeMap, BTreeSet};

/// A cell's identity: an application environment key, or a process
/// dictionary key represented by its literal term.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum EnvKey {
    Application(String, String),
    Dictionary(DictionaryKey),
    PersistentTerm(DictionaryKey),
    LoggerPrimary,
    LoggerModuleLevels,
    LoggerHandlers,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum EnvOp {
    Get,
    GetDefault,
    GetAll,
    ErlangGet,
    ErlangGetDefault,
    ErlangGetAll,
    Fetch,
    FetchBang,
    Put { erlang: bool, options: bool },
    Batch { erlang: bool, options: bool },
    Delete { erlang: bool, options: bool },
    Load { erlang: bool },
    Unload { erlang: bool },
    Suspend,
    Resume,
}

impl EnvOp {
    pub fn resolve(name: &str, arity: usize) -> Option<Self> {
        Some(match (name, arity) {
            ("get_env", 2) => Self::Get,
            ("get_env", 3) => Self::GetDefault,
            ("get_all_env", 1) => Self::GetAll,
            ("fetch_env", 2) => Self::Fetch,
            ("fetch_env!", 2) => Self::FetchBang,
            ("put_env", 3 | 4) => Self::Put {
                erlang: false,
                options: arity == 4,
            },
            ("put_all_env", 1 | 2) => Self::Batch {
                erlang: false,
                options: arity == 2,
            },
            ("delete_env", 2 | 3) => Self::Delete {
                erlang: false,
                options: arity == 3,
            },
            ("load", 1) => Self::Load { erlang: false },
            ("unload", 1) => Self::Unload { erlang: false },
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Get => "Application.get_env/2",
            Self::GetDefault => "Application.get_env/3",
            Self::GetAll => "Application.get_all_env/1",
            Self::ErlangGet => "application.get_env/2",
            Self::ErlangGetDefault => "application.get_env/3",
            Self::ErlangGetAll => "application.get_all_env/1",
            Self::Fetch => "Application.fetch_env/2",
            Self::FetchBang => "Application.fetch_env!/2",
            Self::Put { erlang, options } => match (erlang, options) {
                (false, false) => "Application.put_env/3",
                (false, true) => "Application.put_env/4",
                (true, false) => "application.set_env/3",
                (true, true) => "application.set_env/4",
            },
            Self::Batch { erlang, options } => match (erlang, options) {
                (false, false) => "Application.put_all_env/1",
                (false, true) => "Application.put_all_env/2",
                (true, false) => "application.set_env/1",
                (true, true) => "application.set_env/2",
            },
            Self::Delete { erlang, options } => match (erlang, options) {
                (false, false) => "Application.delete_env/2",
                (false, true) => "Application.delete_env/3",
                (true, false) => "application.unset_env/2",
                (true, true) => "application.unset_env/3",
            },
            Self::Load { erlang: false } => "Application.load/1",
            Self::Load { erlang: true } => "application.load/1",
            Self::Unload { erlang: false } => "Application.unload/1",
            Self::Unload { erlang: true } => "application.unload/1",
            Self::Suspend => "sys.suspend/1",
            Self::Resume => "sys.resume/1",
        }
    }
}

pub struct EnvCell {
    /// An application configuration value used as the module in apply/3.
    pub module_receivers: BTreeMap<Vec<String>, BTreeSet<String>>,
    pub name: EnvKey,
    /// Storage layout: the configured value and every stored value.
    pub layout: Type,
    /// The configured starting value, typed by its own layout.
    pub initial: Option<TypedExpr>,
    pub defaults: Option<TypedExpr>,
    pub persisted: Option<TypedExpr>,
}

#[derive(Default)]
pub struct EnvState {
    pub(super) read_keys: BTreeMap<(usize, u32), BTreeSet<String>>,
    /// (call depth, variable version) -> possible configuration cell indices.
    pub origins: BTreeMap<(usize, u32), BTreeSet<usize>>,
    pub cells: Vec<EnvCell>,
    pub index: BTreeMap<EnvKey, usize>,
    pub writes: BTreeMap<EnvKey, BTreeSet<Type>>,
    pub deletions: BTreeSet<EnvKey>,
    pub unknown_application: Option<Diagnostic>,
    pub lifecycle: BTreeSet<String>,
    pub controller: bool,
}

impl Analyzer<'_> {
    pub(super) fn lower_application_env(
        &mut self,
        op: EnvOp,
        args: Vec<TypedExpr>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        if matches!(
            op,
            EnvOp::Get
                | EnvOp::GetDefault
                | EnvOp::GetAll
                | EnvOp::ErlangGetAll
                | EnvOp::Fetch
                | EnvOp::FetchBang
                | EnvOp::ErlangGet
                | EnvOp::ErlangGetDefault
        ) && args
            .iter()
            .take(2)
            .any(|arg| !matches!(arg.kind, ExprKind::Atom(_)))
            && let Some(apps) = self.read_key_choices(&args[0])
            && let Some(keys) = match args.get(1) {
                Some(key) => self
                    .read_key_choices(key)
                    .map(|keys| keys.into_iter().map(Some).collect()),
                None => Some(vec![None]),
            }
        {
            return self.selected_environment_read(op, args, apps, keys, span);
        }
        let mut args = args.into_iter();
        let app_arg = args.next().expect("resolved application argument");
        if let EnvOp::Batch { .. } = op {
            return self.lower_environment_batch(op, app_arg, args.next(), span);
        }
        if matches!(op, EnvOp::Suspend | EnvOp::Resume) {
            return self.control_application_environment(op, &app_arg);
        }
        let ExprKind::Atom(app) = &app_arg.kind else {
            return Err(self.reject(
                "EXN-TYPE",
                format!("{} needs a literal application name", op.name()),
                &app_arg.span,
            ));
        };
        let app = app.clone();
        if matches!(op, EnvOp::GetAll | EnvOp::ErlangGetAll) {
            let snapshot = self.application_env_snapshot(&app, op.name(), span)?;
            return Ok((snapshot.ty, snapshot.kind));
        }
        let project_app = self.project.applications.contains(&app);
        let unknown_application = || {
            self.reject(
                "EXN-CALL",
                format!(
                    "{} names application :{app}, which is not part of this Mix project",
                    op.name()
                ),
                &app_arg.span,
            )
        };
        if matches!(op, EnvOp::Load { .. } | EnvOp::Unload { .. }) {
            return self.application_lifecycle(op, app, span);
        }
        let mutation = matches!(op, EnvOp::Put { .. } | EnvOp::Delete { .. });
        if !project_app
            && !mutation
            && !self
                .env_layouts
                .keys()
                .chain(self.env.writes.keys())
                .any(|key| matches!(key, EnvKey::Application(name, _) if name == &app))
        {
            if op == EnvOp::ErlangGet {
                let key = args.next().expect("resolved key");
                let undefined = TypedExpr {
                    id: format!("{}.undefined", key.id),
                    span: span.clone(),
                    ty: Type::ATOM,
                    kind: ExprKind::Atom("undefined".into()),
                };
                return Ok((Type::ATOM, ExprKind::Block(vec![key, undefined])));
            }
            if op == EnvOp::ErlangGetDefault {
                let key = args.next().expect("resolved key");
                let default = args.next().expect("resolved default");
                return Ok((default.ty, ExprKind::Block(vec![key, default])));
            }
            // A later expression can give this app an environment. The driver
            // reports the missing app after environment layouts stabilize.
            if self.env.unknown_application.is_none() {
                let diagnostic = unknown_application();
                self.env.unknown_application = Some(diagnostic);
            }
        }
        if project_app {
            self.require_native_runtime_config(op.name(), span)?;
        }
        let key_arg = args.next().expect("resolved application environment key");
        let ExprKind::Atom(key) = &key_arg.kind else {
            return Err(self.reject(
                "EXN-TYPE",
                format!("{} needs a literal key", op.name()),
                &key_arg.span,
            ));
        };
        let cell = self.environment_cell(app.clone(), key.clone())?;
        let (layout, configured) = {
            let cell = &self.env.cells[cell];
            (cell.layout, cell.initial.is_some())
        };
        let env_key = EnvKey::Application(app.clone(), key.clone());
        let written = self
            .env
            .writes
            .get(&env_key)
            .is_some_and(|writes| !writes.is_empty())
            || self.env_layouts.contains_key(&env_key);
        let stored = configured || written;
        let always_set = configured
            && !self.env_lifecycle.contains(&app)
            && !self.env.lifecycle.contains(&app)
            && !self.env_deletions.contains(&env_key)
            && !self.env.deletions.contains(&env_key);
        let value = TypedExpr {
            id: format!("{}.value", key_arg.id),
            span: span.clone(),
            ty: layout,
            kind: ExprKind::EnvValue,
        };
        let nil = || TypedExpr {
            id: format!("{}.nil", key_arg.id),
            span: span.clone(),
            ty: Type::ATOM,
            kind: ExprKind::Atom("nil".into()),
        };
        Ok(match op {
            EnvOp::Put { .. } => {
                let value = args.next().expect("resolved application environment value");
                self.env.writes.entry(env_key).or_default().insert(value.ty);
                return self.lower_environment_update(
                    op,
                    (cell, layout),
                    Some(value),
                    args.next(),
                    &key_arg,
                );
            }
            EnvOp::Delete { .. } => {
                self.env.deletions.insert(env_key);
                return self.lower_environment_update(
                    op,
                    (cell, layout),
                    None,
                    args.next(),
                    &key_arg,
                );
            }
            EnvOp::Get | EnvOp::GetDefault | EnvOp::ErlangGetDefault => {
                let default = match op {
                    EnvOp::GetDefault | EnvOp::ErlangGetDefault => {
                        args.next().expect("resolved default")
                    }
                    _ => nil(),
                };
                let ty = match (stored, always_set) {
                    (_, true) => layout,
                    (true, false) => self.shapes.union([layout, default.ty]),
                    (false, false) => default.ty,
                };
                if !stored {
                    return Ok((default.ty, default.kind));
                }
                let eager_default = matches!(op, EnvOp::GetDefault | EnvOp::ErlangGetDefault);
                let absent = (!always_set).then(|| {
                    let kind = if eager_default {
                        ExprKind::CaseValue {
                            subject: 0,
                            steps: Vec::new(),
                        }
                    } else {
                        ExprKind::Atom("nil".into())
                    };
                    Box::new(TypedExpr {
                        id: format!("{}.default", key_arg.id),
                        span: default.span.clone(),
                        ty: default.ty,
                        kind,
                    })
                });
                let read = ExprKind::EnvRead {
                    cell,
                    present: Box::new(value),
                    absent,
                };
                if !eager_default {
                    return Ok((ty, read));
                }
                let clause = CaseClause {
                    checks: Vec::new(),
                    bindings: Vec::new(),
                    guards: Vec::new(),
                    body: TypedExpr {
                        id: format!("{}.environment", key_arg.id),
                        span: span.clone(),
                        ty,
                        kind: read,
                    },
                };
                self.case_expression(vec![default], vec![clause], true, MatchFailure::Unreachable)
            }
            EnvOp::Fetch | EnvOp::ErlangGet => {
                let missing = if op == EnvOp::ErlangGet {
                    "undefined"
                } else {
                    "error"
                };
                let found = self.shapes.tuple(vec![Type::ATOM, layout]);
                let ty = match (stored, always_set) {
                    (_, true) => found,
                    (true, false) => self.shapes.union([found, Type::ATOM]),
                    (false, false) => return Ok((Type::ATOM, ExprKind::Atom(missing.into()))),
                };
                let absent = (!always_set).then(|| {
                    Box::new(TypedExpr {
                        id: format!("{}.error", key_arg.id),
                        span: span.clone(),
                        ty: Type::ATOM,
                        kind: ExprKind::Atom(missing.into()),
                    })
                });
                let ok = TypedExpr {
                    id: format!("{}.ok", key_arg.id),
                    span: span.clone(),
                    ty: Type::ATOM,
                    kind: ExprKind::Atom("ok".into()),
                };
                let present = TypedExpr {
                    id: format!("{}.found", key_arg.id),
                    span: span.clone(),
                    ty: found,
                    kind: ExprKind::Tuple(vec![ok, value]),
                };
                (
                    ty,
                    ExprKind::EnvRead {
                        cell,
                        present: Box::new(present),
                        absent,
                    },
                )
            }
            EnvOp::FetchBang => {
                let message = format!(
                    "could not fetch application environment :{key} for application :{app} because configuration at :{key} was not set"
                );
                self.record_capability("raise", "Application.fetch_env!/2");
                let raise = TypedExpr {
                    id: format!("{}.missing", key_arg.id),
                    span: span.clone(),
                    ty: Type::ATOM,
                    kind: ExprKind::Raise(
                        RaiseKind::Argument,
                        Box::new(TypedExpr {
                            id: format!("{}.message", key_arg.id),
                            span: span.clone(),
                            ty: Type::Binary,
                            kind: ExprKind::Binary(message.into_bytes()),
                        }),
                        self.source_origin(),
                    ),
                };
                if !stored {
                    return Ok((Type::ATOM, raise.kind));
                }
                (
                    layout,
                    ExprKind::EnvRead {
                        cell,
                        present: Box::new(value),
                        absent: (!always_set).then(|| Box::new(raise)),
                    },
                )
            }
            EnvOp::Load { .. }
            | EnvOp::Unload { .. }
            | EnvOp::GetAll
            | EnvOp::ErlangGetAll
            | EnvOp::Batch { .. }
            | EnvOp::Suspend
            | EnvOp::Resume => {
                unreachable!("handled above")
            }
        })
    }

    fn require_native_runtime_config(
        &self,
        operation: &str,
        span: &Span,
    ) -> Result<(), Diagnostic> {
        let Some(path) = &self.project.runtime_config else {
            return Ok(());
        };
        let reason = self
            .project
            .runtime_config_error
            .as_deref()
            .unwrap_or("it is not evaluated natively");
        Err(self.reject(
            "EXN-UNSUPPORTED",
            format!("{operation} would miss values from {path}, which cannot be evaluated natively: {reason}"),
            span,
        ))
    }

    /// The cell for an application and key, created on first use with the
    /// configured value lowered as a literal.
    fn environment_cell(&mut self, app: String, key: String) -> Result<usize, Diagnostic> {
        let env_key = EnvKey::Application(app.clone(), key.clone());
        if let Some(&cell) = self.env.index.get(&env_key) {
            return Ok(cell);
        }
        let caller = self
            .stack
            .last()
            .expect("lowering a source function")
            .instance
            .clone();
        let project = self.project;
        let initial = match project
            .application_env
            .iter()
            .find(|entry| entry.app == app && entry.key == key)
        {
            Some(entry) => Some(self.expression(&entry.value, &caller, &[])?),
            None => None,
        };
        let (defaults, persisted) = if self.env_lifecycle.contains(&app) {
            let spec = project
                .application_specs
                .iter()
                .find(|spec| spec.app == app)
                .expect("lifecycle requires a bundled application resource");
            let defaults = spec
                .defaults
                .get(&key)
                .map(|value| self.expression(value, &caller, &[]))
                .transpose()?;
            let persisted = spec
                .persisted
                .get(&key)
                .map(|value| self.expression(value, &caller, &[]))
                .transpose()?;
            (defaults, persisted)
        } else {
            (None, None)
        };
        let layout = self
            .env_layouts
            .get(&env_key)
            .copied()
            .or_else(|| initial.as_ref().map(|initial| initial.ty))
            .unwrap_or(Type::ATOM);
        let cell = self.env.cells.len();
        self.env.cells.push(EnvCell {
            module_receivers: Default::default(),
            name: env_key.clone(),
            layout,
            initial,
            defaults,
            persisted,
        });
        self.env.index.insert(env_key, cell);
        Ok(cell)
    }

    fn already_loaded(&mut self, app: String, span: &Span) -> (Type, ExprKind) {
        let atom = |value: &str, suffix: &str| TypedExpr {
            id: format!("application_load.{app}.{suffix}"),
            span: span.clone(),
            ty: Type::ATOM,
            kind: ExprKind::Atom(value.into()),
        };
        let inner_ty = self.shapes.tuple(vec![Type::ATOM, Type::ATOM]);
        let inner = TypedExpr {
            id: format!("application_load.{app}.reason"),
            span: span.clone(),
            ty: inner_ty,
            kind: ExprKind::Tuple(vec![atom("already_loaded", "tag"), atom(&app, "app")]),
        };
        let ty = self.shapes.tuple(vec![Type::ATOM, inner_ty]);
        (ty, ExprKind::Tuple(vec![atom("error", "status"), inner]))
    }

    /// Storage layouts of written cells after this pass: the configured
    /// value and every value stored into the cell. Cells that are only read
    /// keep their configured layout without another pass.
    pub(super) fn refined_environment(&mut self) -> BTreeMap<EnvKey, Type> {
        let mut layouts = BTreeMap::new();
        for cell in &self.env.cells {
            let writes = self.env.writes.get(&cell.name);
            if writes.is_none() && cell.defaults.is_none() && cell.persisted.is_none() {
                continue;
            }
            let members = cell
                .initial
                .iter()
                .chain(&cell.defaults)
                .chain(&cell.persisted)
                .map(|initial| initial.ty)
                .chain(writes.into_iter().flatten().copied())
                .collect::<Vec<_>>();
            layouts.insert(cell.name.clone(), members);
        }
        layouts
            .into_iter()
            .map(|(key, members)| (key, self.shapes.union(members)))
            .collect()
    }
}
