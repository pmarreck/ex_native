//! The name is a term with exact equality, independent of its inferred layout.
use super::{Analyzer, Diagnostic, ExprKind, Span, Type, TypedExpr};
use crate::analysis::Capability;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum GlobalName {
    Register,
    Lookup,
    Unregister,
}

impl GlobalName {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Register => "global.register_name/2",
            Self::Lookup => "global.whereis_name/1",
            Self::Unregister => "global.unregister_name/1",
        }
    }
}

impl Analyzer<'_> {
    pub(super) fn global_name(
        &mut self,
        op: GlobalName,
        args: Vec<TypedExpr>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        if !self.shapes.is_ets_term(args[0].ty) {
            return Err(self.reject("EXN-TYPE", "cannot encode global registration key", span));
        }
        self.record_capability(Capability::ACTOR_GLOBAL, op.name());
        let pid = self.shapes.actor_pid();
        let result = match op {
            GlobalName::Lookup => self.shapes.union([Type::ATOM, pid]),
            GlobalName::Unregister | GlobalName::Register => Type::ATOM,
        };
        Ok((result, ExprKind::GlobalName(op, args, pid)))
    }
}
