//! The atoms an expression's atom alternative can take, when they are known.
//!
//! The type lattice has a single atom type, so matching `nil` or `false`
//! cannot remove it from a union by itself. Some expressions produce atoms
//! only from known literals: a process dictionary or environment read
//! reports a missing value as one atom, and `:os.getenv/1` returns `false`.
//! A case on such an expression whose earlier clauses take all of those
//! atoms leaves later clauses without the atom alternative, which `x || y`
//! and library idioms such as `case :os.getenv(name) do false -> ...; value
//! -> ... end` rely on.

use super::{Analyzer, ExprKind, SystemEnvOp, Type, TypedExpr};
use std::collections::BTreeSet;

impl Analyzer<'_> {
    pub(super) fn known_atoms(&self, expr: &TypedExpr) -> Option<BTreeSet<String>> {
        let without_atoms = |ty: Type| {
            !self
                .shapes
                .alternatives(&ty)
                .iter()
                .any(|member| member.is_atom())
        };
        match &expr.kind {
            ExprKind::Atom(atom) => Some(BTreeSet::from([atom.clone()])),
            ExprKind::Block(expressions) => {
                expressions.last().and_then(|last| self.known_atoms(last))
            }
            ExprKind::Variable(_) if expr.ty.is_atom() => {
                self.literal_module(expr).map(|atom| BTreeSet::from([atom]))
            }
            ExprKind::Dictionary {
                present, absent, ..
            } if without_atoms(present.ty) => self.known_atoms(absent),
            ExprKind::EnvRead {
                present,
                absent: Some(absent),
                ..
            } if without_atoms(present.ty) => self.known_atoms(absent),
            ExprKind::OsGetenv { .. } => Some(BTreeSet::from(["false".to_owned()])),
            ExprKind::SystemEnv {
                default: Some(default),
                ..
            } => self.known_atoms(default),
            ExprKind::SystemEnv { op, .. } => {
                let missing = if *op == SystemEnvOp::Fetch {
                    "error"
                } else {
                    "nil"
                };
                Some(BTreeSet::from([missing.to_owned()]))
            }
            _ if without_atoms(expr.ty) => Some(BTreeSet::new()),
            _ => None,
        }
    }
}
