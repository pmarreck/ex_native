//! Lower the two sides of sys:replace_state through ordinary try and
//! case expressions. The caller receives a tagged response. The server
//! always replies, even when the state function throws or exits.
use super::{
    Analyzer, Api, Diagnostic, ExprKind, Request, RequestKind, ServerCallback, ServerOutcome,
    Shape, Span, Type, TypedExpr,
};
use crate::analysis::{
    CaseClause, CatchReason, MatchFailure, RaiseOrigin, TransferKind, erlang_error::ErrorOperand,
};

struct Site<'a>(&'a Span);

impl Site<'_> {
    fn expr(&self, id: &str, ty: Type, kind: ExprKind) -> TypedExpr {
        TypedExpr {
            id: format!("sys.replace_state.{id}"),
            span: self.0.clone(),
            ty,
            kind,
        }
    }
    fn atom(&self, name: &str) -> TypedExpr {
        self.expr(name, Type::ATOM, ExprKind::Atom(name.into()))
    }
    fn tuple(&self, a: &mut Analyzer<'_>, tag: &str, values: Vec<TypedExpr>) -> TypedExpr {
        let fields: Vec<_> = std::iter::once(self.atom(tag)).chain(values).collect();
        let ty = a
            .shapes
            .tagged_tuple(fields.iter().map(|x| x.ty).collect(), tag);
        self.expr(tag, ty, ExprKind::Tuple(fields))
    }
    fn bind(&self, a: &mut Analyzer<'_>, subject: TypedExpr, body: TypedExpr) -> TypedExpr {
        let clause = CaseClause {
            checks: vec![],
            bindings: vec![],
            guards: vec![],
            body,
        };
        let (ty, kind) =
            a.case_expression(vec![subject], vec![clause], true, MatchFailure::Unreachable);
        self.expr("bound", ty, kind)
    }
    fn failure(
        &self,
        a: &mut Analyzer<'_>,
        class: &str,
        reason: Type,
        state: Type,
    ) -> Box<TypedExpr> {
        // The generic catch emitter projects the transfer from the last case subject.
        let value = self.expr(
            "caught",
            reason,
            ExprKind::CaseValue {
                subject: 0,
                steps: vec![],
            },
        );
        let reply = self.failed_reply(a, class, value, state);
        Box::new(self.bind(a, self.expr("reason", reason, ExprKind::TryReason), reply))
    }

    fn failed_reply(
        &self,
        a: &mut Analyzer<'_>,
        class: &str,
        value: TypedExpr,
        state: Type,
    ) -> TypedExpr {
        let location = self.tuple(a, "gen_server", vec![self.atom("system_replace_state")]);
        let cause = self.tuple(a, class, vec![value]);
        let detail = self.tuple(a, "callback_failed", vec![location, cause]);
        let error = self.tuple(a, "error", vec![detail]);
        let prior = self.expr("prior", state, ExprKind::GenServerInput(1));
        self.tuple(a, "reply", vec![error, prior])
    }
}

impl Analyzer<'_> {
    pub(super) fn state_replacement(
        &mut self,
        request: Request,
        state: Type,
        span: &Span,
    ) -> Result<ServerCallback, Diagnostic> {
        let site = Site(span);
        let function = site.expr("fun", request.payload.ty(), ExprKind::GenServerInput(0));
        let invocation = if let Some(Shape::Union(layouts)) = self.shapes.get(function.ty).cloned()
        {
            let mut clauses = Vec::new();
            for (index, layout) in layouts.into_iter().enumerate() {
                let member = ErrorOperand::member(&function, Some(index), layout);
                let body = self.replacement_branch(member.value(layout, None), state, span)?;
                let mut clause = member.clause(&mut self.shapes, None, body.kind);
                clause.body.ty = body.ty;
                clauses.push(clause);
            }
            let (ty, kind) =
                self.case_expression(vec![function], clauses, true, MatchFailure::Unreachable);
            site.expr("dispatch", ty, kind)
        } else {
            self.replacement_branch(function, state, span)?
        };
        let result = invocation.ty;
        let bad_return = self
            .shapes
            .tagged_tuple(vec![Type::ATOM, result], "bad_return_value");
        Ok(ServerCallback {
            request,
            message: self.gen_server_request_message(request),
            invocation,
            outcome: ServerOutcome {
                result,
                tag: Some("reply".into()),
                bad_return,
                thrown: None,
            },
        })
    }

    fn replacement_branch(
        &mut self,
        function: TypedExpr,
        state: Type,
        span: &Span,
    ) -> Result<TypedExpr, Diagnostic> {
        let site = Site(span);
        let prior = site.expr("prior", state, ExprKind::GenServerInput(1));
        // sys sends the request before applying the function. A bad fun
        // or arity is an exception inside system_replace_state, and the
        // original function and argument must survive in the reason.
        match self.shapes.function_arity(function.ty) {
            Some(1) => {}
            Some(_) => {
                let args = site.expr(
                    "args",
                    self.shapes.list(Some(state)),
                    ExprKind::List {
                        items: vec![prior],
                        tail: None,
                    },
                );
                let pair = site.expr(
                    "arity",
                    self.shapes.tuple(vec![function.ty, args.ty]),
                    ExprKind::Tuple(vec![function, args]),
                );
                let reason = site.tuple(self, "badarity", vec![pair]);
                return Ok(site.failed_reply(self, "error", reason, state));
            }
            None => {
                let reason = site.tuple(self, "badfun", vec![function]);
                return Ok(site.failed_reply(self, "error", reason, state));
            }
        }
        let (ty, kind) = self.invoke_values("sys.replace_state", span, function, vec![prior])?;
        let body = site.expr("invoke", ty, kind);
        self.require_sendable(&body)?;
        let value = || {
            site.expr(
                "new",
                ty,
                ExprKind::CaseValue {
                    subject: 0,
                    steps: vec![],
                },
            )
        };
        let ok = site.tuple(self, "ok", vec![value()]);
        let reply = site.tuple(self, "reply", vec![ok, value()]);
        let success = site.bind(self, site.expr("result", ty, ExprKind::TryValue), reply);
        let mut caught = Vec::new();
        for (class, label) in [(TransferKind::Throw, "throw"), (TransferKind::Exit, "exit")] {
            if let Some(reason) = self.caught_type(&body, |kind| match kind {
                ExprKind::Transfer(actual, payload, _) if *actual == class => Some(payload.ty),
                _ => None,
            })? {
                caught.push((
                    CatchReason::Transfer(class),
                    site.failure(self, label, reason, state),
                ));
            }
        }
        let layout = self.catch_error_layout(&body)?;
        let failure = site.failure(self, "error", layout.reason, state);
        caught.push((CatchReason::Error(layout), failure));
        self.record_capability("catch-error", "catch :error");
        let result = self
            .shapes
            .union(std::iter::once(success.ty).chain(caught.iter().map(|(_, handler)| handler.ty)));
        let invocation = site.expr(
            "handle",
            result,
            ExprKind::TryHandle {
                body: Box::new(body),
                success: Some(Box::new(success)),
                caught,
                rescues: vec![],
            },
        );
        Ok(invocation)
    }

    pub(super) fn replace_state(
        &mut self,
        destination: TypedExpr,
        function: TypedExpr,
        timeout: Option<TypedExpr>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        if self.target != crate::analysis::Target::Actor {
            return Err(self.reject(
                "EXN-TARGET",
                "sys.replace_state requires the actor target; build with --actor",
                span,
            ));
        }
        let (ty, kind) = self.server_request(
            Api::Erlang,
            RequestKind::ReplaceState,
            destination,
            function,
            timeout,
            span,
        )?;
        if ty.is_atom() {
            // Until a server is discovered only transport failures are reachable.
            return Ok((ty, kind));
        }
        let subject = Site(span).expr("response", ty, kind);
        let variants = self.shapes.alternatives(&ty).to_vec();
        let mut clauses = Vec::new();
        for (index, &layout) in variants.iter().enumerate() {
            let operand =
                ErrorOperand::member(&subject, (variants.len() > 1).then_some(index), layout);
            let Some(Shape::Tuple(fields)) = self.shapes.get(layout) else {
                unreachable!()
            };
            let (tag, payload) = (fields[0], fields[1]);
            for label in ["error", "ok"] {
                if !self.shapes.may_have_tuple_tag(ty, layout, label) {
                    continue;
                }
                let value = operand.value(payload, Some(1));
                let body = if label == "error" {
                    self.record_capability("erlang-error", "erlang.error/1");
                    Site(span).expr(
                        "raise",
                        Type::ATOM,
                        ExprKind::ErlangRaise {
                            reason: Box::new(value),
                            origin: self.source_origin().map(RaiseOrigin::Call),
                        },
                    )
                } else {
                    value
                };
                let mut clause = operand.clause(&mut self.shapes, Some((label, tag)), body.kind);
                clause.body.ty = body.ty;
                clauses.push(clause);
            }
        }
        Ok(self.case_expression(vec![subject], clauses, true, MatchFailure::Unreachable))
    }
}
