//! Persistent terms with keys resolved from literal terms at compilation.

use super::app_env::{EnvKey, EnvironmentPersistence};
use super::dictionary::DictionaryKey;
use super::pattern::{CaseClause, MatchFailure};
use super::{Analyzer, BifArgumentDetails, ExprKind, Target, Type, TypedExpr};
use crate::diagnostic::{Diagnostic, Span};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Op {
    Get,
    GetDefault,
    Snapshot,
    Put,
    Erase,
}

impl Op {
    pub fn resolve(name: &str, arity: usize) -> Option<Self> {
        Some(match (name, arity) {
            ("get", 0) => Self::Snapshot,
            ("get", 1) => Self::Get,
            ("get", 2) => Self::GetDefault,
            ("put", 2) => Self::Put,
            ("erase", 1) => Self::Erase,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Get => "persistent_term.get/1",
            Self::GetDefault => "persistent_term.get/2",
            Self::Snapshot => "persistent_term.get/0",
            Self::Put => "persistent_term.put/2",
            Self::Erase => "persistent_term.erase/1",
        }
    }
}

impl Analyzer<'_> {
    pub(super) fn lower_persistent_term(
        &mut self,
        op: Op,
        args: Vec<TypedExpr>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        if op == Op::Snapshot {
            return Ok(self.persistent_term_snapshot(span));
        }
        let mut args = args.into_iter();
        let key = args.next().expect("resolved persistent term key");
        let Some(key_name) = DictionaryKey::from_literal(&key) else {
            return Err(self.reject(
                "EXN-UNSUPPORTED",
                format!(
                    "{} needs a literal key: an atom, integer, binary, or tuple of those",
                    op.name()
                ),
                &key.span,
            ));
        };
        self.lower_shared_term(EnvKey::PersistentTerm(key_name), op, args.next(), span)
    }

    pub(super) fn lower_shared_term(
        &mut self,
        identity: EnvKey,
        op: Op,
        argument: Option<TypedExpr>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let value = |id: &str, ty, kind| TypedExpr {
            id: format!("{}.{id}", op.name()),
            span: span.clone(),
            ty,
            kind,
        };
        let cell = self.dictionary_cell(identity.clone());
        match op {
            Op::Put => {
                let stored = argument.expect("resolved shared term value");
                if self.target == Target::Actor && !self.shapes.is_sendable(stored.ty) {
                    return Err(self.reject(
                        "EXN-TYPE",
                        format!("{} needs a sendable value in an actor build", op.name()),
                        &stored.span,
                    ));
                }
                self.env
                    .writes
                    .entry(identity.clone())
                    .or_default()
                    .insert(stored.ty);
                let layout = self.dictionary_layout(&identity, cell);
                Ok((
                    Type::ATOM,
                    ExprKind::EnvWrite {
                        cell,
                        layout,
                        value: Some(Box::new(stored)),
                        persistent: EnvironmentPersistence::Literal(false),
                    },
                ))
            }
            Op::Erase => Ok((Type::ATOM, ExprKind::PersistentTermErase(cell))),
            Op::Get | Op::GetDefault => {
                let layout = self.dictionary_layout(&identity, cell);
                let present = value("stored", layout, ExprKind::EnvValue);
                let default = argument;
                let ty = default.as_ref().map_or(layout, |default| {
                    if self.env_layouts.contains_key(&identity)
                        || self.env.writes.contains_key(&identity)
                    {
                        self.shapes.union([layout, default.ty])
                    } else {
                        default.ty
                    }
                });
                if ty.canonical_key() != layout.canonical_key()
                    && !self.env_layouts.contains_key(&identity)
                    && !self.env.writes.contains_key(&identity)
                {
                    let default = default.expect("type of an absent key comes from the default");
                    return Ok((default.ty, default.kind));
                }
                let absent = match &default {
                    Some(default) => value(
                        "default",
                        default.ty,
                        ExprKind::CaseValue {
                            subject: 0,
                            steps: Vec::new(),
                        },
                    ),
                    None => value(
                        "missing",
                        Type::ATOM,
                        ExprKind::BifArgumentError {
                            details: BifArgumentDetails::Literal(
                                "  * 1st argument: no persistent term stored with this key\n"
                                    .into(),
                            ),
                            origin: None,
                        },
                    ),
                };
                let read = ExprKind::EnvRead {
                    cell,
                    present: Box::new(present),
                    absent: Some(Box::new(absent)),
                };
                let Some(default) = default else {
                    return Ok((ty, read));
                };
                // The default expression is an argument and runs even on a hit.
                let clause = CaseClause {
                    checks: Vec::new(),
                    bindings: Vec::new(),
                    guards: Vec::new(),
                    body: value("read", ty, read),
                };
                Ok(self.case_expression(
                    vec![default],
                    vec![clause],
                    true,
                    MatchFailure::Unreachable,
                ))
            }
            Op::Snapshot => unreachable!("a snapshot takes no key"),
        }
    }

    fn persistent_term_snapshot(&mut self, span: &Span) -> (Type, ExprKind) {
        let keys: BTreeSet<_> = self
            .env_layouts
            .keys()
            .chain(self.env.writes.keys())
            .filter_map(|key| match key {
                EnvKey::PersistentTerm(key) => Some(key.clone()),
                _ => None,
            })
            .collect();
        let value = |id: String, ty, kind| TypedExpr {
            id: format!("persistent_term.snapshot.{id}"),
            span: span.clone(),
            ty,
            kind,
        };
        let entries: Vec<_> = keys
            .into_iter()
            .enumerate()
            .map(|(index, key)| {
                let identity = EnvKey::PersistentTerm(key.clone());
                let cell = self.dictionary_cell(identity.clone());
                let layout = self.dictionary_layout(&identity, cell);
                let key =
                    self.dictionary_key_value(key, span, format!("persistent_term.key.{index}"));
                let pair = self.shapes.tuple(vec![key.ty, layout]);
                let stored = value(format!("{index}.stored"), layout, ExprKind::EnvValue);
                (
                    cell,
                    value(
                        format!("{index}.pair"),
                        pair,
                        ExprKind::Tuple(vec![key, stored]),
                    ),
                )
            })
            .collect();
        let element = (!entries.is_empty())
            .then(|| self.shapes.union(entries.iter().map(|(_, term)| term.ty)));
        let list = self.shapes.list(element);
        let items = |id, items| value(id, list, ExprKind::List { items, tail: None });
        let mut snapshot = items("end".into(), Vec::new());
        if entries.is_empty() {
            return (list, snapshot.kind);
        }
        for (index, (cell, entry)) in entries.into_iter().enumerate().rev() {
            let read = value(
                format!("{index}.read"),
                list,
                ExprKind::EnvRead {
                    cell,
                    present: Box::new(items(format!("{index}.present"), vec![entry])),
                    absent: Some(Box::new(items(format!("{index}.absent"), Vec::new()))),
                },
            );
            snapshot = value(
                format!("{index}.rest"),
                list,
                ExprKind::ListAppend(Box::new(read), Box::new(snapshot)),
            );
        }
        (list, ExprKind::PersistentTermSnapshot(Box::new(snapshot)))
    }
}
