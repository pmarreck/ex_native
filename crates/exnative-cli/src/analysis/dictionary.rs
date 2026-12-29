//! The process dictionary with literal keys.
//!
//! Each literal key the program names becomes a typed cell of the same kind
//! as an application environment cell: it starts empty, and its storage
//! layout is the union of every value a reached put stores, which the
//! analysis driver refines to a fixed point. Native programs keep the cells
//! on their one thread. Actor programs give each process its own cells.

use super::app_env::{EnvCell, EnvKey};
use super::pattern::{CaseClause, MatchFailure};
use super::{Analyzer, ExprKind, Target, Type, TypedExpr};
use crate::analysis::Capability;
use crate::compare::Comparison;
use crate::diagnostic::{Diagnostic, Span};
use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum DictionaryKey {
    Atom(String),
    Integer(i64),
    Binary(Vec<u8>),
    Tuple(Vec<Self>),
}

/// What a process dictionary operation does to its cell.
pub enum DictAction {
    Read,
    Store(Box<TypedExpr>),
    Erase,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum DictOp {
    ErlangPut,
    ErlangGet,
    ErlangGetAll,
    ErlangGetKeys,
    ErlangGetKeysMatching,
    ErlangErase,
    ErlangEraseAll,
    Put,
    Get,
    GetDefault,
    GetAll,
    GetKeys,
    GetKeysMatching,
    Delete,
}

impl DictOp {
    pub fn resolve(module: &str, name: &str, arity: usize) -> Option<Self> {
        Some(match (module, name, arity) {
            ("erlang", "put", 2) => Self::ErlangPut,
            ("erlang", "get", 1) => Self::ErlangGet,
            ("erlang", "get", 0) => Self::ErlangGetAll,
            ("erlang", "get_keys", 0) => Self::ErlangGetKeys,
            ("erlang", "get_keys", 1) => Self::ErlangGetKeysMatching,
            ("erlang", "erase", 1) => Self::ErlangErase,
            ("erlang", "erase", 0) => Self::ErlangEraseAll,
            ("Process", "put", 2) => Self::Put,
            ("Process", "get", 1) => Self::Get,
            ("Process", "get", 0) => Self::GetAll,
            ("Process", "get", 2) => Self::GetDefault,
            ("Process", "get_keys", 0) => Self::GetKeys,
            ("Process", "get_keys", 1) => Self::GetKeysMatching,
            ("Process", "delete", 1) => Self::Delete,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::ErlangPut => "erlang.put/2",
            Self::ErlangGet => "erlang.get/1",
            Self::ErlangGetAll => "erlang.get/0",
            Self::ErlangGetKeys => "erlang.get_keys/0",
            Self::ErlangGetKeysMatching => "erlang.get_keys/1",
            Self::ErlangErase => "erlang.erase/1",
            Self::ErlangEraseAll => "erlang.erase/0",
            Self::Put => "Process.put/2",
            Self::Get => "Process.get/1",
            Self::GetDefault => "Process.get/2",
            Self::GetAll => "Process.get/0",
            Self::GetKeys => "Process.get_keys/0",
            Self::GetKeysMatching => "Process.get_keys/1",
            Self::Delete => "Process.delete/1",
        }
    }

    /// Erlang's functions report a missing key as `undefined`; Elixir's
    /// replace it with `nil`.
    fn missing(self) -> &'static str {
        match self {
            Self::ErlangPut | Self::ErlangGet | Self::ErlangErase => "undefined",
            Self::Put | Self::Get | Self::GetDefault | Self::Delete => "nil",
            Self::ErlangGetAll
            | Self::ErlangGetKeys
            | Self::ErlangGetKeysMatching
            | Self::ErlangEraseAll
            | Self::GetAll
            | Self::GetKeys
            | Self::GetKeysMatching => {
                unreachable!("a snapshot returns only populated cells")
            }
        }
    }
}

impl Analyzer<'_> {
    pub(super) fn lower_dictionary(
        &mut self,
        op: DictOp,
        args: Vec<TypedExpr>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        if matches!(
            op,
            DictOp::ErlangGetAll
                | DictOp::ErlangGetKeys
                | DictOp::ErlangGetKeysMatching
                | DictOp::ErlangEraseAll
                | DictOp::GetAll
                | DictOp::GetKeys
                | DictOp::GetKeysMatching
        ) {
            let snapshot = self.dictionary_snapshot(op, args.into_iter().next(), span);
            return Ok((snapshot.ty, snapshot.kind));
        }
        let mut args = args.into_iter();
        let key = args.next().expect("resolved process dictionary key");
        let Some(name) = DictionaryKey::from_literal(&key) else {
            return Err(self.reject(
                "EXN-UNSUPPORTED",
                format!(
                    "{} needs a literal key: an atom, integer, binary, or tuple of those",
                    op.name()
                ),
                &key.span,
            ));
        };
        let env_key = EnvKey::Dictionary(name);
        let cell = self.dictionary_cell(env_key.clone());
        let stored = self
            .env
            .writes
            .get(&env_key)
            .is_some_and(|writes| !writes.is_empty())
            || self.env_layouts.contains_key(&env_key);
        self.record_capability(Capability::PROCESS_DICTIONARY, op.name());
        let absent = match op {
            DictOp::GetDefault => args.next().expect("resolved default"),
            _ => TypedExpr {
                id: format!("{}.missing", key.id),
                span: span.clone(),
                ty: self.shapes.atom(op.missing()),
                kind: ExprKind::Atom(op.missing().into()),
            },
        };
        let value = match op {
            DictOp::Put | DictOp::ErlangPut => {
                let value = args.next().expect("resolved process dictionary value");
                if self.target == Target::Actor && !self.shapes.is_sendable(value.ty) {
                    return Err(self.reject(
                        "EXN-TYPE",
                        format!("{} needs a sendable value in an actor build", op.name()),
                        &value.span,
                    ));
                }
                self.env
                    .writes
                    .entry(env_key.clone())
                    .or_default()
                    .insert(value.ty);
                Some(value)
            }
            _ => None,
        };
        // Until the driver refines the layout, the stores seen so far in
        // this pass type the cell, so reads after a put are not left with
        // the placeholder layout.
        let layout = self.dictionary_layout(&env_key, cell);
        let present = TypedExpr {
            id: format!("{}.value", key.id),
            span: span.clone(),
            ty: layout,
            kind: ExprKind::EnvValue,
        };
        let action = match (op, value) {
            (_, Some(value)) => DictAction::Store(Box::new(value)),
            // A key nothing stores is always missing.
            _ if !stored => return Ok((absent.ty, absent.kind)),
            (DictOp::Delete | DictOp::ErlangErase, None) => DictAction::Erase,
            (_, None) => DictAction::Read,
        };
        if self.target == Target::Actor {
            self.record_capability(Capability::ACTOR_CONTEXT, op.name());
        }
        let ty = if stored {
            self.shapes.union([layout, absent.ty])
        } else {
            absent.ty
        };
        Ok((
            ty,
            ExprKind::Dictionary {
                cell,
                layout,
                action,
                present: Box::new(present),
                absent: Box::new(absent),
                undefined_is_absent: op.missing() == "nil",
            },
        ))
    }

    pub(super) fn dictionary_snapshot(
        &mut self,
        op: DictOp,
        value: Option<TypedExpr>,
        span: &Span,
    ) -> TypedExpr {
        self.record_capability(Capability::PROCESS_DICTIONARY, op.name());
        if self.target == Target::Actor {
            self.record_capability(Capability::ACTOR_CONTEXT, op.name());
        }
        let keys: BTreeSet<_> = self
            .env_layouts
            .keys()
            .chain(self.env.writes.keys())
            .filter_map(|key| match key {
                EnvKey::Dictionary(key) => Some(key.clone()),
                _ => None,
            })
            .collect();
        let keys_only = matches!(
            op,
            DictOp::ErlangGetKeys
                | DictOp::GetKeys
                | DictOp::ErlangGetKeysMatching
                | DictOp::GetKeysMatching
        );
        let mut entries = Vec::with_capacity(keys.len());
        for (index, key) in keys.into_iter().enumerate() {
            let id = format!("dictionary.snapshot.{index}");
            let identity = EnvKey::Dictionary(key.clone());
            let cell = self.dictionary_cell(identity.clone());
            let layout = self.dictionary_layout(&identity, cell);
            let key = self.dictionary_key_value(key, span, format!("{id}.key"));
            let entry = if keys_only {
                key
            } else {
                let pair = self.shapes.tuple(vec![key.ty, layout]);
                TypedExpr {
                    id: format!("{id}.pair"),
                    span: span.clone(),
                    ty: pair,
                    kind: ExprKind::Tuple(vec![
                        key,
                        TypedExpr {
                            id: format!("{id}.value"),
                            span: span.clone(),
                            ty: layout,
                            kind: ExprKind::EnvValue,
                        },
                    ]),
                }
            };
            entries.push((id, cell, layout, entry));
        }

        let element = (!entries.is_empty()).then(|| {
            self.shapes
                .union(entries.iter().map(|(_, _, _, entry)| entry.ty))
        });
        let list = self.shapes.list(element);
        let expression = |id, kind| TypedExpr {
            id,
            span: span.clone(),
            ty: list,
            kind,
        };
        let item_list = |id, items| expression(id, ExprKind::List { items, tail: None });
        let mut snapshot = item_list("dictionary.snapshot.end".into(), Vec::new());
        for (id, cell, layout, entry) in entries.into_iter().rev() {
            let action = if op == DictOp::ErlangEraseAll {
                DictAction::Erase
            } else {
                DictAction::Read
            };
            let present = item_list(format!("{id}.present"), vec![entry]);
            let present = match &value {
                None => present,
                Some(query) => {
                    let matches = TypedExpr {
                        id: format!("{id}.matches"),
                        span: span.clone(),
                        ty: Type::ATOM,
                        kind: ExprKind::Compare(
                            Comparison::ExactEqual,
                            Box::new(TypedExpr {
                                id: format!("{id}.stored"),
                                span: span.clone(),
                                ty: layout,
                                kind: ExprKind::EnvValue,
                            }),
                            Box::new(TypedExpr {
                                id: format!("{id}.query"),
                                span: span.clone(),
                                ty: query.ty,
                                kind: ExprKind::CaseValue {
                                    subject: 0,
                                    steps: Vec::new(),
                                },
                            }),
                        ),
                    };
                    let otherwise = TypedExpr {
                        id: format!("{id}.otherwise"),
                        span: span.clone(),
                        ty: self.shapes.atom("true"),
                        kind: ExprKind::Atom("true".into()),
                    };
                    let unmatched = item_list(format!("{id}.unmatched"), Vec::new());
                    expression(
                        format!("{id}.filtered"),
                        ExprKind::Cond(vec![(matches, present), (otherwise, unmatched)]),
                    )
                }
            };
            let current = expression(
                id.clone(),
                ExprKind::Dictionary {
                    cell,
                    layout,
                    action,
                    present: Box::new(present),
                    absent: Box::new(item_list(format!("{id}.absent"), Vec::new())),
                    undefined_is_absent: false,
                },
            );
            snapshot = expression(
                format!("{id}.remaining"),
                ExprKind::ListAppend(Box::new(current), Box::new(snapshot)),
            );
        }
        if let Some(value) = value {
            let clause = CaseClause {
                checks: Vec::new(),
                bindings: Vec::new(),
                guards: Vec::new(),
                body: snapshot,
            };
            let (_, kind) =
                self.case_expression(vec![value], vec![clause], true, MatchFailure::Unreachable);
            return expression("dictionary.snapshot.filtered".into(), kind);
        }
        snapshot
    }

    pub(super) fn dictionary_layout(&mut self, key: &EnvKey, cell: usize) -> Type {
        if let Some(&layout) = self.env_layouts.get(key) {
            return layout;
        }
        match self.env.writes.get(key) {
            Some(writes) if !writes.is_empty() => {
                let writes: Vec<_> = writes.iter().collect();
                self.shapes.union(writes)
            }
            _ => self.env.cells[cell].layout,
        }
    }

    pub(super) fn dictionary_key_value(
        &mut self,
        key: DictionaryKey,
        span: &Span,
        id: String,
    ) -> TypedExpr {
        let (ty, kind) = match key {
            DictionaryKey::Atom(atom) => (self.shapes.atom(&atom), ExprKind::Atom(atom)),
            DictionaryKey::Integer(number) => (Type::Integer, ExprKind::Integer(number)),
            DictionaryKey::Binary(bytes) => (Type::Binary, ExprKind::Binary(bytes)),
            DictionaryKey::Tuple(keys) => {
                let parts: Vec<_> = keys
                    .into_iter()
                    .enumerate()
                    .map(|(index, key)| {
                        self.dictionary_key_value(key, span, format!("{id}.{index}"))
                    })
                    .collect();
                (
                    self.shapes
                        .tuple(parts.iter().map(|part| part.ty).collect()),
                    ExprKind::Tuple(parts),
                )
            }
        };
        TypedExpr {
            id,
            span: span.clone(),
            ty,
            kind,
        }
    }

    pub(super) fn dictionary_cell(&mut self, key: EnvKey) -> usize {
        if let Some(&cell) = self.env.index.get(&key) {
            return cell;
        }
        // Only stores give a key a value; the driver refines the layout.
        let layout = self.env_layouts.get(&key).copied().unwrap_or(Type::ATOM);
        let cell = self.env.cells.len();
        self.env.cells.push(EnvCell {
            #[cfg(feature = "independent")]
            written_by_application: false,
            #[cfg(feature = "independent")]
            keyword_assignments: None,
            #[cfg(feature = "independent")]
            keyword_read: false,
            #[cfg(feature = "independent")]
            deferred_server_modules: Default::default(),
            #[cfg(feature = "independent")]
            replaced_defaults: Default::default(),
            #[cfg(feature = "independent")]
            written_receivers: Default::default(),
            #[cfg(feature = "independent")]
            application_writes: Default::default(),
            module_receivers: Default::default(),
            element_receivers: Default::default(),
            #[cfg(feature = "independent")]
            map_rows: Default::default(),
            keyword_receivers: Default::default(),
            name: key.clone(),
            layout,
            initial: None,
            defaults: None,
            persisted: None,
        });
        self.env.index.insert(key, cell);
        cell
    }
}

impl DictionaryKey {
    pub(super) fn from_literal(expr: &TypedExpr) -> Option<Self> {
        Some(match &expr.kind {
            ExprKind::Atom(name) => Self::Atom(name.clone()),
            ExprKind::Integer(value) => Self::Integer(*value),
            ExprKind::Binary(bytes) => Self::Binary(bytes.clone()),
            ExprKind::Tuple(items) => Self::Tuple(
                items
                    .iter()
                    .map(Self::from_literal)
                    .collect::<Option<Vec<_>>>()?,
            ),
            _ => return None,
        })
    }
}
