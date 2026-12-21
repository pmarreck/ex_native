//! The server receives the full system command. Only the running
//! callback module, never the module argument, supplies code_change/3.
use super::{
    Analyzer, Api, Diagnostic, ExprKind, FunctionId, Request, RequestKind, ServerCallback, Span,
    Type, TypedExpr,
};

impl Analyzer<'_> {
    pub(super) fn change_code(
        &mut self,
        destination: TypedExpr,
        mut args: std::vec::IntoIter<TypedExpr>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        if self.target != crate::analysis::Target::Actor {
            return Err(self.reject(
                "EXN-TARGET",
                "sys.change_code requires the actor target; build with --actor",
                span,
            ));
        }
        let mut fields = vec![TypedExpr {
            id: format!("{}.change_code.tag", destination.id),
            span: span.clone(),
            ty: Type::ATOM,
            kind: ExprKind::Atom("change_code".into()),
        }];
        fields.extend(args.by_ref().take(3));
        let command = TypedExpr {
            id: format!("{}.change_code.command", destination.id),
            span: span.clone(),
            ty: self
                .shapes
                .tuple(fields.iter().map(|field| field.ty).collect()),
            kind: ExprKind::Tuple(fields),
        };
        self.server_request(
            Api::Erlang,
            RequestKind::ChangeCode,
            destination,
            command,
            args.next(),
            span,
        )
    }

    // The client needs the same reply layouts that the server emits,
    // without observing a second state transition in the client.
    pub(super) fn system_callback(
        &mut self,
        init: &FunctionId,
        state: Type,
        request: Request,
        span: &Span,
    ) -> Result<Option<ServerCallback>, Diagnostic> {
        match request.kind {
            RequestKind::ReplaceState => self.state_replacement(request, state, span).map(Some),
            RequestKind::ChangeCode => self
                .code_change_callback(init, state, request, span)
                .map(Some),
            _ => Ok(None),
        }
    }

    fn code_change_callback(
        &mut self,
        init: &FunctionId,
        state: Type,
        request: Request,
        span: &Span,
    ) -> Result<ServerCallback, Diagnostic> {
        let module = self
            .definitions
            .get(init)
            .and_then(|f| f.module_atom.as_deref())
            .unwrap_or(&init.module)
            .to_owned();
        let name = self.shapes.atom(&module);
        let arg = |id: &str, ty, kind| TypedExpr {
            id: format!("{init}.change_code.{id}"),
            span: span.clone(),
            ty,
            kind,
        };
        let inputs = vec![
            arg("module", name, ExprKind::Atom(module)),
            arg("command", request.payload.ty(), ExprKind::GenServerInput(0)),
            arg("state", state, ExprKind::GenServerInput(1)),
            arg("mode", Type::ATOM, ExprKind::GenServerInput(2)),
        ];
        let callback = FunctionId::new(&init.module, "code_change", 3);
        let name = if self.definitions.get(&callback).is_some_and(|f| f.public) {
            "change_code"
        } else {
            "missing_change"
        };
        let helper = FunctionId::new("ExNative.Native.ServerControl", name, 4);
        if !self
            .definitions
            .get(&helper)
            .is_some_and(|f| f.native_helper)
        {
            return Err(self.reject(
                "EXN-GENSERVER",
                "sys.change_code requires the native server control helper",
                span,
            ));
        }
        let (target, ty) = self.visit(&helper, &inputs, span)?;
        let invocation = arg("result", ty, ExprKind::Call(target, inputs));
        let mut outcome = self.server_outcome(&invocation)?;
        outcome.tag = Some("reply".into());
        Ok(ServerCallback {
            request,
            message: self.gen_server_request_message(request),
            invocation,
            outcome,
        })
    }
}
