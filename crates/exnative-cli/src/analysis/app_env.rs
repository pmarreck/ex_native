//! Application environment adapters for Mix projects.
//!
//! The frontend reports each project application's starting environment: its
//! .app defaults overridden by the loaded configuration. Every application
//! and key named by a reached call becomes a typed cell. A cell's storage
//! layout is the union of its configured value and every value a reached
//! `Application.put_env/3` stores; the analysis driver refines these layouts
//! to a fixed point the same way it refines actor message layouts.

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
    Put,
    ErlangPut,
    Delete,
    ErlangDelete,
    Load,
}

impl EnvOp {
    pub fn resolve(name: &str, arity: usize) -> Option<Self> {
        Some(match (name, arity) {
            ("get_env", 2) => Self::Get,
            ("get_env", 3) => Self::GetDefault,
            ("get_all_env", 1) => Self::GetAll,
            ("fetch_env", 2) => Self::Fetch,
            ("fetch_env!", 2) => Self::FetchBang,
            ("put_env", 3) => Self::Put,
            ("delete_env", 2) => Self::Delete,
            ("load", 1) => Self::Load,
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
            Self::Put => "Application.put_env/3",
            Self::ErlangPut => "application.set_env/3",
            Self::Delete => "Application.delete_env/2",
            Self::ErlangDelete => "application.unset_env/2",
            Self::Load => "Application.load/1",
        }
    }
}

pub struct EnvCell {
    pub name: EnvKey,
    /// Storage layout: the configured value and every stored value.
    pub layout: Type,
    /// The configured starting value, typed by its own layout.
    pub initial: Option<TypedExpr>,
}

#[derive(Default)]
pub struct EnvState {
    pub cells: Vec<EnvCell>,
    pub index: BTreeMap<EnvKey, usize>,
    pub writes: BTreeMap<EnvKey, BTreeSet<Type>>,
    pub deletions: BTreeSet<EnvKey>,
}

impl Analyzer<'_> {
    pub(super) fn lower_application_env(
        &mut self,
        op: EnvOp,
        args: Vec<TypedExpr>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let mut args = args.into_iter();
        let app_arg = args.next().expect("resolved application argument");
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
        if !self.project.applications.contains(&app) {
            if op == EnvOp::ErlangGet {
                let key = args.next().expect("resolved key");
                let undefined = TypedExpr {
                    id: format!("{}.undefined", key.id),
                    span: span.clone(),
                    ty: Type::Atom,
                    kind: ExprKind::Atom("undefined".into()),
                };
                return Ok((Type::Atom, ExprKind::Block(vec![key, undefined])));
            }
            if op == EnvOp::ErlangGetDefault {
                let key = args.next().expect("resolved key");
                let default = args.next().expect("resolved default");
                return Ok((default.ty, ExprKind::Block(vec![key, default])));
            }
            return Err(self.reject(
                "EXN-CALL",
                format!(
                    "{} names application :{app}, which is not part of this Mix project",
                    op.name()
                ),
                &app_arg.span,
            ));
        }
        if op == EnvOp::Load {
            return Ok(self.already_loaded(app, span));
        }
        self.require_native_runtime_config(op.name(), span)?;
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
            ty: Type::Atom,
            kind: ExprKind::Atom("nil".into()),
        };
        Ok(match op {
            EnvOp::Put | EnvOp::ErlangPut => {
                let value = args.next().expect("resolved application environment value");
                self.env.writes.entry(env_key).or_default().insert(value.ty);
                (
                    Type::Atom,
                    ExprKind::EnvWrite {
                        cell,
                        layout,
                        value: Some(Box::new(value)),
                    },
                )
            }
            EnvOp::Delete | EnvOp::ErlangDelete => {
                self.env.deletions.insert(env_key);
                (
                    Type::Atom,
                    ExprKind::EnvWrite {
                        cell,
                        layout,
                        value: None,
                    },
                )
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
                let found = self.shapes.tuple(vec![Type::Atom, layout]);
                let ty = match (stored, always_set) {
                    (_, true) => found,
                    (true, false) => self.shapes.union([found, Type::Atom]),
                    (false, false) => return Ok((Type::Atom, ExprKind::Atom(missing.into()))),
                };
                let absent = (!always_set).then(|| {
                    Box::new(TypedExpr {
                        id: format!("{}.error", key_arg.id),
                        span: span.clone(),
                        ty: Type::Atom,
                        kind: ExprKind::Atom(missing.into()),
                    })
                });
                let ok = TypedExpr {
                    id: format!("{}.ok", key_arg.id),
                    span: span.clone(),
                    ty: Type::Atom,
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
                    ty: Type::Atom,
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
                    return Ok((Type::Atom, raise.kind));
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
            EnvOp::Load | EnvOp::GetAll | EnvOp::ErlangGetAll => unreachable!("handled above"),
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

    pub(super) fn application_env_snapshot(
        &mut self,
        app: &str,
        operation: &str,
        span: &Span,
    ) -> Result<TypedExpr, Diagnostic> {
        let keys = if self.project.applications.iter().any(|name| name == app) {
            self.require_native_runtime_config(operation, span)?;
            self.project
                .application_env
                .iter()
                .filter(|entry| entry.app == app)
                .map(|entry| entry.key.clone())
                .chain(
                    self.env_layouts
                        .keys()
                        .chain(self.env.writes.keys())
                        .filter_map(|key| match key {
                            EnvKey::Application(owner, name) if owner == app => Some(name.clone()),
                            _ => None,
                        }),
                )
                .collect::<BTreeSet<_>>()
        } else {
            BTreeSet::new()
        };
        let mut entries = Vec::with_capacity(keys.len());
        for key in keys {
            let cell = self.environment_cell(app.to_owned(), key.clone())?;
            let layout = self.env.cells[cell].layout;
            let pair = self.shapes.tuple(vec![Type::Atom, layout]);
            entries.push((key, cell, layout, pair));
        }
        let element =
            (!entries.is_empty()).then(|| self.shapes.union(entries.iter().map(|entry| entry.3)));
        let list = self.shapes.list(element);
        let typed = |id, ty, kind| TypedExpr {
            id,
            span: span.clone(),
            ty,
            kind,
        };
        let list_kind = |items| ExprKind::List { items, tail: None };
        let mut snapshot = typed(
            format!("application.{app}.env.end"),
            list,
            list_kind(Vec::new()),
        );
        for (key, cell, layout, pair) in entries.into_iter().rev() {
            let id = format!("application.{app}.env.{key}");
            let pair = typed(
                format!("{id}.pair"),
                pair,
                ExprKind::Tuple(vec![
                    typed(format!("{id}.key"), Type::Atom, ExprKind::Atom(key)),
                    typed(format!("{id}.value"), layout, ExprKind::EnvValue),
                ]),
            );
            let entry = typed(
                id.clone(),
                list,
                ExprKind::EnvRead {
                    cell,
                    present: Box::new(typed(format!("{id}.present"), list, list_kind(vec![pair]))),
                    absent: Some(Box::new(typed(
                        format!("{id}.absent"),
                        list,
                        list_kind(Vec::new()),
                    ))),
                },
            );
            snapshot = typed(
                format!("{id}.entries"),
                list,
                ExprKind::ListAppend(Box::new(entry), Box::new(snapshot)),
            );
        }
        Ok(snapshot)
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
        let layout = match (self.env_layouts.get(&env_key), &initial) {
            (Some(&layout), _) => layout,
            (None, Some(initial)) => initial.ty,
            // Only stores can give this cell a value; the driver refines it.
            (None, None) => Type::Atom,
        };
        let cell = self.env.cells.len();
        self.env.cells.push(EnvCell {
            name: env_key.clone(),
            layout,
            initial,
        });
        self.env.index.insert(env_key, cell);
        Ok(cell)
    }

    fn already_loaded(&mut self, app: String, span: &Span) -> (Type, ExprKind) {
        let atom = |value: &str, suffix: &str| TypedExpr {
            id: format!("application_load.{app}.{suffix}"),
            span: span.clone(),
            ty: Type::Atom,
            kind: ExprKind::Atom(value.into()),
        };
        let inner_ty = self.shapes.tuple(vec![Type::Atom, Type::Atom]);
        let inner = TypedExpr {
            id: format!("application_load.{app}.reason"),
            span: span.clone(),
            ty: inner_ty,
            kind: ExprKind::Tuple(vec![atom("already_loaded", "tag"), atom(&app, "app")]),
        };
        let ty = self.shapes.tuple(vec![Type::Atom, inner_ty]);
        (ty, ExprKind::Tuple(vec![atom("error", "status"), inner]))
    }

    /// Storage layouts of written cells after this pass: the configured
    /// value and every value stored into the cell. Cells that are only read
    /// keep their configured layout without another pass.
    pub(super) fn refined_environment(&mut self) -> BTreeMap<EnvKey, Type> {
        let mut layouts = BTreeMap::new();
        for (key, writes) in &self.env.writes {
            let cell = self.env.index[key];
            let mut members: Vec<Type> = self.env.cells[cell]
                .initial
                .iter()
                .map(|initial| initial.ty)
                .collect();
            members.extend(writes.iter().copied());
            layouts.insert(key.clone(), members);
        }
        layouts
            .into_iter()
            .map(|(key, members)| (key, self.shapes.union(members)))
            .collect()
    }
}
