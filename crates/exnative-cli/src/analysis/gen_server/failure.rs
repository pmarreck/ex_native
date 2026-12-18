use super::{Analyzer, ExprKind, ServerCallback, Shape};
use crate::analysis::CanonicalTypes;
use crate::analysis::TransferKind;
use std::collections::BTreeSet;

impl Analyzer<'_> {
    pub(super) fn server_exit_frame(
        &mut self,
        reason: super::Type,
        receiver: super::Type,
        payload: super::Type,
        timeout: Option<super::Type>,
    ) -> super::Type {
        let values = self
            .shapes
            .union([receiver, payload].into_iter().chain(timeout));
        let args = self.shapes.list(Some(values));
        let mfa = self
            .shapes
            .tuple(vec![super::Type::ATOM, super::Type::ATOM, args]);
        self.shapes.tuple(vec![reason, mfa])
    }

    pub(super) fn server_call_reasons(
        &self,
        callback: &ServerCallback,
        reasons: &mut CanonicalTypes,
    ) {
        let result = callback.invocation.ty;
        for &member in self.shapes.alternatives(&result) {
            if let Some(Shape::Tuple(fields)) = self.shapes.get(member)
                && fields.len() == 3
                && callback.tag.as_ref().is_none_or(|tag| tag == "stop")
                && self.shapes.may_have_tuple_tag(result, member, "stop")
            {
                reasons.extend(self.shapes.alternatives(&fields[1]).iter().copied());
            }
        }
        let ExprKind::Call(target, _) = &callback.invocation.kind else {
            unreachable!()
        };
        let mut pending = vec![target.clone()];
        let mut measured = BTreeSet::new();
        while let Some(function) = pending.pop() {
            if !measured.insert(function.clone()) {
                continue;
            }
            if let Some(definition) = self.lowered.get(&function) {
                definition
                    .body
                    .walk(&mut |expression| match &expression.kind {
                        ExprKind::Transfer(TransferKind::Exit, reason, _)
                            if !matches!(reason.kind, ExprKind::GenServerFailure) =>
                        {
                            reasons.extend(self.shapes.alternatives(&reason.ty).iter().copied());
                        }
                        ExprKind::Call(target, _) => pending.push(target.clone()),
                        _ => {}
                    });
            }
        }
    }
}
