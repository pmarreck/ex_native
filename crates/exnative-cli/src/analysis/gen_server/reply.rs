use super::{Analyzer, Diagnostic, ExprKind, Type, TypedExpr};

pub struct ServerReply {
    pub from: TypedExpr,
    pub value: TypedExpr,
    pub message: Type,
}

impl Analyzer<'_> {
    pub(in crate::analysis) fn server_reply(
        &mut self,
        from: TypedExpr,
        value: TypedExpr,
        label: &'static str,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let expected = self.gen_server_from();
        if !self.shapes.same_repr(from.ty, expected) {
            return Err(self.reject(
                "EXN-GENSERVER",
                "GenServer.reply/2 expects a callback's from tuple",
                &from.span,
            ));
        }
        self.require_sendable(&value)?;
        let reference = self.shapes.actor_reference();
        let message = self.shapes.tuple(vec![reference, value.ty]);
        self.observed_messages.insert((message, None));
        self.servers.observed_replies.insert(value.ty);
        self.record_capability("gen-server", label);
        Ok((
            Type::ATOM,
            ExprKind::GenServerReply(Box::new(ServerReply {
                from,
                value,
                message,
            })),
        ))
    }
}
