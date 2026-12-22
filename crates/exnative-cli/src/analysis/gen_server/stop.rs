use super::{
    Analyzer, Diagnostic, ExprKind, FunctionId, Request, RequestKind, Span, Type, TypedExpr,
};

pub struct ServerStop {
    pub system: bool,
    pub message: Type,
    pub reason: Type,
}

impl Analyzer<'_> {
    pub(in crate::analysis) fn server_stop_callback(&mut self, request: Request) -> ServerStop {
        let message = self.gen_server_request_message(request);
        ServerStop {
            system: request.kind == RequestKind::Terminate,
            message,
            reason: request.payload.ty(),
        }
    }

    pub(super) fn server_termination(
        &mut self,
        init: &FunctionId,
        state: Type,
        span: &Span,
    ) -> Result<Option<TypedExpr>, Diagnostic> {
        let reason = self.actor_exit;
        let method = FunctionId::new(&init.module, "terminate", 2);
        let terminate = if self
            .definitions
            .get(&method)
            .is_some_and(|definition| definition.public)
        {
            let input = |index, ty| TypedExpr {
                id: format!("{init}.terminate.{index}"),
                span: span.clone(),
                ty,
                kind: ExprKind::GenServerInput(index),
            };
            let inputs = vec![input(0, reason), input(1, state)];
            let (target, result) = self.visit(&method, &inputs, span)?;
            self.servers.terminators.insert(target.clone());
            Some(TypedExpr {
                id: format!("{init}.terminate"),
                span: span.clone(),
                ty: result,
                kind: ExprKind::Call(target, inputs),
            })
        } else {
            None
        };
        Ok(terminate)
    }

    pub(in crate::analysis) fn server_stop(
        &mut self,
        api: super::Api,
        destination: TypedExpr,
        reason: Option<TypedExpr>,
        timeout: Option<TypedExpr>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let mut literal = |value: &str| TypedExpr {
            id: format!("{}.stop.{value}", destination.id),
            span: span.clone(),
            ty: self.shapes.atom(value),
            kind: ExprKind::Atom(value.into()),
        };
        let reason = reason.unwrap_or_else(|| literal("normal"));
        let timeout = timeout.unwrap_or_else(|| literal("infinity"));
        self.server_request(
            api,
            RequestKind::Stop,
            destination,
            reason,
            Some(timeout),
            span,
        )
    }
}
