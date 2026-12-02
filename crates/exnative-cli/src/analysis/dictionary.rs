//! The process dictionary with literal keys.
//!
//! Each literal key the program names becomes a typed cell of the same kind
//! as an application environment cell: it starts empty, and its storage
//! layout is the union of every value a reached put stores, which the
//! analysis driver refines to a fixed point. Native programs keep the cells
//! on their one thread. Actor programs give each process its own cells.

use super::app_env::{EnvCell, EnvKey};
use super::{Analyzer, ExprKind, Target, Type, TypedExpr};
use crate::diagnostic::{Diagnostic, Span};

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
    ErlangErase,
    Put,
    Get,
    GetDefault,
    Delete,
}

impl DictOp {
    pub fn resolve(module: &str, name: &str, arity: usize) -> Option<Self> {
        Some(match (module, name, arity) {
            ("erlang", "put", 2) => Self::ErlangPut,
            ("erlang", "get", 1) => Self::ErlangGet,
            ("erlang", "erase", 1) => Self::ErlangErase,
            ("Process", "put", 2) => Self::Put,
            ("Process", "get", 1) => Self::Get,
            ("Process", "get", 2) => Self::GetDefault,
            ("Process", "delete", 1) => Self::Delete,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::ErlangPut => "erlang.put/2",
            Self::ErlangGet => "erlang.get/1",
            Self::ErlangErase => "erlang.erase/1",
            Self::Put => "Process.put/2",
            Self::Get => "Process.get/1",
            Self::GetDefault => "Process.get/2",
            Self::Delete => "Process.delete/1",
        }
    }

    /// Erlang's functions report a missing key as `undefined`; Elixir's
    /// replace it with `nil`.
    fn missing(self) -> &'static str {
        match self {
            Self::ErlangPut | Self::ErlangGet | Self::ErlangErase => "undefined",
            Self::Put | Self::Get | Self::GetDefault | Self::Delete => "nil",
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
        let mut args = args.into_iter();
        let key = args.next().expect("resolved process dictionary key");
        let Some(name) = literal_key(&key) else {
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
        self.record_capability("process-dictionary", op.name());
        let absent = match op {
            DictOp::GetDefault => args.next().expect("resolved default"),
            _ => TypedExpr {
                id: format!("{}.missing", key.id),
                span: span.clone(),
                ty: Type::Atom,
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
        let layout = match self.env_layouts.get(&env_key) {
            Some(&layout) => layout,
            None => match self.env.writes.get(&env_key) {
                Some(writes) if !writes.is_empty() => {
                    let writes: Vec<_> = writes.iter().copied().collect();
                    self.shapes.union(writes)
                }
                _ => self.env.cells[cell].layout,
            },
        };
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
            self.record_capability("actor-context", op.name());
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

    fn dictionary_cell(&mut self, key: EnvKey) -> usize {
        if let Some(&cell) = self.env.index.get(&key) {
            return cell;
        }
        // Only stores give a key a value; the driver refines the layout.
        let layout = self.env_layouts.get(&key).copied().unwrap_or(Type::Atom);
        let cell = self.env.cells.len();
        self.env.cells.push(EnvCell {
            name: key.clone(),
            layout,
            initial: None,
        });
        self.env.index.insert(key, cell);
        cell
    }
}

/// A literal key's identity, written as Elixir source.
fn literal_key(expr: &TypedExpr) -> Option<String> {
    Some(match &expr.kind {
        ExprKind::Atom(name) => format!(":{name:?}"),
        ExprKind::Integer(value) => value.to_string(),
        ExprKind::Binary(bytes) => {
            let bytes: Vec<_> = bytes.iter().map(u8::to_string).collect();
            format!("<<{}>>", bytes.join(", "))
        }
        ExprKind::Tuple(items) => {
            let items = items.iter().map(literal_key).collect::<Option<Vec<_>>>()?;
            format!("{{{}}}", items.join(", "))
        }
        _ => return None,
    })
}
