//! An explicit send of an OTP request uses the same callback as the
//! library API. Its reply can be received without a library call site.
use super::Type;
use super::{Analyzer, ExprKind, Request, RequestKind, TypedExpr};
use crate::shapes::Shape;

impl Analyzer<'_> {
    // A via directory can forward the packet intact. Its send/2 callback
    // may then see a parameter whose tag has already been widened.
    pub(in crate::analysis) fn observe_directory_cast(&mut self, payload: &TypedExpr) {
        let payload = self.server_payload_type(payload).canonical_key();
        self.servers.observed.insert(Request {
            kind: RequestKind::Cast,
            payload,
        });
    }

    pub(in crate::analysis) fn observe_server_packet(&mut self, value: &TypedExpr) {
        let ExprKind::Tuple(fields) = &value.kind else {
            return;
        };
        let (kind, payload) = match (value.first_tuple_atom(), fields.as_slice()) {
            (Some("$gen_cast"), [_, payload]) => (RequestKind::Cast, payload),
            (Some("$gen_call"), [_, from, payload]) => {
                let expected = self.gen_server_from();
                if !self.shapes.same_repr(from.ty, expected) {
                    return;
                }
                (RequestKind::Call, payload)
            }
            _ => return,
        };
        let request = Request {
            kind,
            payload: self.server_payload_type(payload).canonical_key(),
        };
        self.servers.observed.insert(request);
        if kind == RequestKind::Call {
            self.servers.raw_calls.insert(request);
        }
    }

    // A raw send and a library request with the same literal payload
    // must select the same callback instance.
    pub(super) fn server_payload_type(&mut self, payload: &TypedExpr) -> Type {
        if let ExprKind::Tuple(_) = &payload.kind
            && let Some(tag) = payload.first_tuple_atom()
            && let Some(Shape::Tuple(fields)) = self.shapes.get(payload.ty)
        {
            return self.shapes.tagged_tuple(fields.clone(), tag);
        }
        payload.ty
    }

    pub(in crate::analysis) fn packet_replies(
        &self,
        plan: &super::GenServerStartPlan,
        replies: &mut Vec<Type>,
    ) {
        if !self.servers.raw_calls.is_empty() {
            for callback in &plan.callbacks {
                if self.servers.raw_calls.contains(&callback.request) {
                    self.server_reply_layouts(callback, replies);
                }
            }
        }
    }
}
