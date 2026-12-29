//! An explicit send of an OTP request uses the same callback as the
//! library API. Its reply can be received without a library call site.
use super::Type;
use super::{Analyzer, ExprKind, Request, RequestKind, TypedExpr};
use crate::analysis::Capability;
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
                let Some(kind) = self.server_call_kind(from.ty) else {
                    return;
                };
                (kind, payload)
            }
            _ => return,
        };
        let request = Request {
            kind,
            payload: self.server_payload_type(payload).canonical_key(),
        };
        self.servers.observed.insert(request);
        if kind.is_call() {
            self.servers.raw_calls.insert(request);
        }
    }

    pub(super) fn server_call_kind(&mut self, from: Type) -> Option<RequestKind> {
        for kind in [RequestKind::Call, RequestKind::AliasCall] {
            let expected = self.gen_server_from(kind);
            if self.shapes.same_repr(from, expected) {
                if kind == RequestKind::AliasCall {
                    self.record_capability(Capability::PROCESS_ALIASES, "gen_server reply tag");
                }
                return Some(kind);
            }
        }
        None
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
        replies: &mut Vec<(RequestKind, Type)>,
    ) {
        // Every reachable reply needs a wire representation. A client
        // analyzed before this server's start may only know the layouts
        // returned by earlier servers.
        for callback in &plan.callbacks {
            if callback.request.kind == RequestKind::Call
                || self.servers.raw_calls.contains(&callback.request)
            {
                let mut results = Vec::new();
                self.server_reply_layouts(callback, &mut results);
                replies.extend(results.into_iter().map(|ty| (callback.request.kind, ty)));
            }
        }
    }
}

impl Analyzer<'_> {
    pub(in crate::analysis) fn server_reply_tag(&mut self, kind: RequestKind) -> Type {
        let reference = self.shapes.actor_reference();
        if kind == RequestKind::AliasCall {
            self.shapes.improper_cons(Type::ATOM, reference)
        } else {
            reference
        }
    }

    pub(super) fn gen_server_from(&mut self, kind: RequestKind) -> Type {
        let pid = self.shapes.actor_pid();
        let tag = self.server_reply_tag(kind);
        self.shapes.tuple(vec![pid, tag])
    }

    pub(super) fn gen_server_request_message(&mut self, request: Request) -> Type {
        let mut fields = vec![Type::ATOM];
        if request.kind != RequestKind::Cast {
            fields.push(self.gen_server_from(request.kind));
        }
        fields.push(
            if matches!(
                request.kind,
                RequestKind::ReplaceState | RequestKind::Terminate
            ) {
                self.shapes.tuple(vec![Type::ATOM, request.payload.ty()])
            } else {
                request.payload.ty()
            },
        );
        self.shapes.tuple(fields)
    }
}
