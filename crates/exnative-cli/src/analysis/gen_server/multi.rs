//! A standalone node can service multiple occurrences of itself in a
//! single request. The reply shape is shared with a regular call, while
//! missing, failed and timed-out nodes go into a second list.
use super::{Analyzer, Api, Diagnostic, ExprKind, RequestKind, Span, Type, TypedExpr};
use crate::analysis::Capability;

pub struct MultiCall {
    pub nodes: Option<TypedExpr>,
    pub reply: Type,
}

impl Analyzer<'_> {
    pub(super) fn multi_call(
        &mut self,
        api: Api,
        first: TypedExpr,
        mut args: std::vec::IntoIter<TypedExpr>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let (nodes, name) = if args.len() == 1 {
            (None, first)
        } else {
            if !matches!(self.shapes.list_element(first.ty),Some(element) if element.is_none_or(|ty| ty.is_atom()))
            {
                return Err(self.reject(
                    "EXN-GENSERVER",
                    "multi_call requires a list of node atoms",
                    &first.span,
                ));
            }
            (Some(first), args.next().expect("registered name"))
        };
        if !name.ty.is_atom() {
            return Err(self.reject(
                "EXN-GENSERVER",
                "multi_call requires a registered name",
                &name.span,
            ));
        }
        let request = args.next().expect("request");
        let timeout = args.next().unwrap_or_else(|| TypedExpr {
            id: format!("{}.infinite", name.id),
            span: span.clone(),
            ty: Type::ATOM,
            kind: ExprKind::Atom("infinity".into()),
        });
        let (reply, kind) =
            self.server_request(api, RequestKind::Call, name, request, Some(timeout), span)?;
        let ExprKind::GenServerRequest(mut plan) = kind else {
            unreachable!("call request")
        };
        self.record_capability(Capability::TIME, "gen_server.multi_call/4");
        plan.multi = Some(MultiCall { nodes, reply });
        let pair = self.shapes.tuple(vec![Type::ATOM, reply]);
        let replies = self.shapes.list(Some(pair));
        let missing = self.shapes.list(Some(Type::ATOM));
        Ok((
            self.shapes.tuple(vec![replies, missing]),
            ExprKind::GenServerRequest(plan),
        ))
    }
}
