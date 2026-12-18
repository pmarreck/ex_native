use super::{Analyzer, Diagnostic, ExprKind, FunctionId, Shape, Span, Type, TypedExpr};

pub struct ServerActions {
    pub continuation: Option<Type>,
    pub continued: Option<ServerEvent>,
    pub received: Option<ServerEvent>,
}

pub struct ServerEvent {
    pub invocation: TypedExpr,
    pub outcome: super::ServerOutcome,
}

impl Analyzer<'_> {
    pub(super) fn observe_continuations(
        &mut self,
        initializer: &FunctionId,
        result: Type,
        literal_tag: Option<&str>,
        init: bool,
    ) {
        let mut payloads = Vec::new();
        for &member in self.shapes.alternatives(&result) {
            let Some(Shape::Tuple(fields)) = self.shapes.get(member) else {
                continue;
            };
            let tag = |label| {
                literal_tag.is_none_or(|literal| literal == label)
                    && self.shapes.may_have_tuple_tag(result, member, label)
            };
            let has_action = if init {
                fields.len() == 3 && tag("ok")
            } else {
                fields.len() == 3 && tag("noreply") || fields.len() == 4 && tag("reply")
            };
            if !has_action {
                continue;
            }
            let action = *fields.last().expect("callback action");
            for &layout in self.shapes.alternatives(&action) {
                if let Some(Shape::Tuple(fields)) = self.shapes.get(layout)
                    && let [Type::Atom(_), payload] = fields.as_slice()
                    && self.shapes.may_have_tuple_tag(action, layout, "continue")
                {
                    payloads.push(*payload);
                }
            }
        }
        payloads.extend(
            self.servers
                .observed_continuations
                .get(initializer)
                .copied(),
        );
        if !payloads.is_empty() {
            let layout = self.shapes.union(payloads);
            self.servers
                .observed_continuations
                .insert(initializer.clone(), layout);
        }
    }

    pub(super) fn server_actions(
        &mut self,
        init: &FunctionId,
        state: Type,
        initialized: Type,
        span: &Span,
    ) -> Result<ServerActions, Diagnostic> {
        self.observe_continuations(init, initialized, None, true);
        let continuation = match (
            self.servers.prior_continuations.get(init).copied(),
            self.servers.observed_continuations.get(init).copied(),
        ) {
            (Some(previous), Some(current)) => Some(self.shapes.union([previous, current])),
            (current, None) | (None, current) => current,
        };
        let continued = continuation
            .map(|data| self.server_event(init, "handle_continue", state, data, span))
            .transpose()?
            .flatten();
        let message = self.actor_message.map_or(Type::ATOM, |mailbox| {
            self.shapes.union([Type::ATOM, mailbox])
        });
        let received = self.server_event(init, "handle_info", state, message, span)?;
        Ok(ServerActions {
            continuation,
            continued,
            received,
        })
    }

    fn server_event(
        &mut self,
        initializer: &FunctionId,
        name: &str,
        state: Type,
        input_type: Type,
        span: &Span,
    ) -> Result<Option<ServerEvent>, Diagnostic> {
        let method = FunctionId::new(&initializer.module, name, 2);
        if !self
            .definitions
            .get(&method)
            .is_some_and(|definition| definition.public)
        {
            return Ok(None);
        }
        let slot = |index, ty| TypedExpr {
            id: format!("{method}.in.{index}"),
            span: span.clone(),
            ty,
            kind: ExprKind::GenServerInput(index),
        };
        let args = vec![slot(0, input_type), slot(1, state)];
        let (target, result) = self.visit(&method, &args, span)?;
        let invocation = TypedExpr {
            id: format!("{method}.out"),
            span: span.clone(),
            ty: result,
            kind: ExprKind::Call(target, args),
        };
        let outcome = self.server_outcome(&invocation)?;
        self.observe_server_states(initializer, state, outcome.result, outcome.tag.as_deref());
        self.observe_continuations(initializer, outcome.result, outcome.tag.as_deref(), false);
        Ok(Some(ServerEvent {
            invocation,
            outcome,
        }))
    }
}
