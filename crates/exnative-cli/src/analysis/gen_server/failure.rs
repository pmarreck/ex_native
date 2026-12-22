use super::{Analyzer, ExprKind, ServerCallback, Shape};
use crate::analysis::CanonicalTypes;
use crate::analysis::TransferKind;
use std::collections::BTreeSet;

impl Analyzer<'_> {
    pub(super) fn server_exit_frame(
        &mut self,
        operation: super::Type,
        reason: super::Type,
        receiver: super::Type,
        payload: Option<super::Type>,
        timeout: Option<super::Type>,
    ) -> super::Type {
        let values = self
            .shapes
            .union(std::iter::once(receiver).chain(payload).chain(timeout));
        let args = self.shapes.list(Some(values));
        let mfa = self.shapes.tuple(vec![super::Type::ATOM, operation, args]);
        self.shapes.tuple(vec![reason, mfa])
    }

    pub(super) fn server_call_reasons(
        &self,
        callback: &ServerCallback,
        reasons: &mut CanonicalTypes,
    ) {
        let result = callback.outcome.result;
        reasons.insert(callback.outcome.bad_return);
        for &member in self.shapes.alternatives(&result) {
            if let Some(Shape::Tuple(fields)) = self.shapes.get(member)
                && fields.len() == 3
                && callback
                    .outcome
                    .tag
                    .as_ref()
                    .is_none_or(|tag| tag == "stop")
                && self.shapes.may_have_tuple_tag(result, member, "stop")
            {
                reasons.extend(self.shapes.alternatives(&fields[1]).iter().copied());
            }
        }
        let ExprKind::Call(target, _) = &callback.invocation.kind else {
            unreachable!()
        };
        self.collect_server_exits(vec![target.clone()], reasons);
    }

    // A failing terminate/2 replaces the original exit. Visit the lowered
    // helpers after all starts have been analyzed, including later starts.
    pub(in crate::analysis) fn termination_exits(&self, reasons: &mut CanonicalTypes) {
        self.collect_server_exits(self.servers.terminators.iter().cloned().collect(), reasons);
    }

    fn collect_server_exits(
        &self,
        mut pending: Vec<super::FunctionId>,
        reasons: &mut CanonicalTypes,
    ) {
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

impl super::ServerAnalysis {
    // A caught call exit may itself become an exception term and then
    // appear in another attempt to infer that same call. Use the existing
    // nominal exit for just these cycles. Other calls keep their own reasons.
    pub(in crate::analysis) fn find_call_cycles(
        &mut self,
        shapes: &mut crate::shapes::Shapes,
        exceptions: &CanonicalTypes,
    ) {
        let layouts: Vec<_> = exceptions.iter().map(|ty| shapes.parameter(ty)).collect();
        for (site, frames) in &self.call_frames {
            if frames.iter().any(|frame| {
                let frame = shapes.parameter(frame);
                layouts
                    .iter()
                    .any(|&ty| shapes.contains_call_frame(ty, frame))
            }) {
                self.recursive_calls.insert(site.clone());
            }
        }
    }
}

impl Analyzer<'_> {
    pub(super) fn server_call_reason(
        &mut self,
        kind: super::RequestKind,
        destination: &super::TypedExpr,
        reasons: CanonicalTypes,
    ) -> super::Type {
        if matches!(kind, super::RequestKind::Call | super::RequestKind::Stop)
            && self.servers.recursive_calls.contains(&destination.id)
        {
            // Join new callback reasons into the monitor body on the next
            // pass. The frame itself always refers to the same recursive
            // name, including while that body is still growing.
            self.servers.recursive_reasons.extend(reasons);
            return self.actor_exit;
        }
        self.shapes.union(reasons)
    }
}
