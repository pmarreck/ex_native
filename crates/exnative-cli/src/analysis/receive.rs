//! Resolve selective receives against a refining actor mailbox.
use super::{
    Analyzer, Clause, Diagnostic, Expr, ExprKind, FunctionId, Implementation, MatchFailure, Node,
    PatternNode, Span, Target, Type, TypedExpr,
};
use crate::analysis::Capability;

impl Analyzer<'_> {
    pub(super) fn receive(
        &mut self,
        expr: &Expr,
        clauses: &[Clause],
        timeout: Option<&(Box<Expr>, Box<Expr>)>,
        beam_timeout_span: Option<&Span>,
        caller: &FunctionId,
        params: &[(u32, Type)],
    ) -> Result<(Type, ExprKind), Diagnostic> {
        if self.target == Target::Native {
            // Sending, spawning, and timers need the actor target, so nothing
            // can reach a native program's mailbox and a receive without
            // clauses, such as Process.sleep/1's, only waits.
            if let (true, Some((duration, body))) = (clauses.is_empty(), timeout) {
                let timeout = Box::new(self.expression(duration, caller, params)?);
                let after = Box::new(self.expression(body, caller, params)?);
                self.record_capability(Capability::NATIVE_WAIT, "receive after");
                return Ok((after.ty, ExprKind::NativeWait { timeout, after }));
            }
            return Err(self.actor_error("receive", &expr.span));
        }
        let timeout_failure = timeout
            .filter(|(duration, _)| match &duration.node {
                Node::Variable { .. } => true,
                Node::Integer { decimal } => decimal.parse::<u32>().is_err(),
                _ => false,
            })
            .and_then(|_| {
                let definition = self.definitions[caller];
                let Implementation::Direct { body, .. } = definition.implementation.as_ref()?
                else {
                    return None;
                };
                if definition.lifted || !std::ptr::eq(expr, body) {
                    return None;
                }
                if let Some(span) = beam_timeout_span {
                    return Some(span.clone());
                }
                // Inert arms retain the definition line for the loaded wait instruction.
                let inert_clauses = clauses.iter().all(|clause| {
                    clause.guards.is_empty()
                        && matches!(
                            clause.patterns.as_slice(),
                            [pattern] if matches!(
                                &pattern.node,
                                PatternNode::Literal { value } if matches!(value.node, Node::Atom { .. })
                            )
                        )
                        && matches!(
                            clause.body.node,
                            Node::Atom { .. } | Node::Binary { .. } | Node::Integer { .. }
                        )
                });
                inert_clauses.then(|| definition.span.clone())
            });
        let after = if let Some((duration, body)) = timeout {
            Some((
                Box::new(self.expression(duration, caller, params)?),
                Box::new(self.expression(body, caller, params)?),
            ))
        } else {
            None
        };
        let message_layout = self.actor_message.or_else(|| {
            (!self.observed_messages.is_empty())
                .then(|| self.shapes.union_with_tags(self.observed_messages.tagged()))
                .map(|ty| self.shapes.parameter(ty))
        });
        if clauses.is_empty() || message_layout.is_none() {
            let mut literal = |id: &str, atom: &str| {
                Box::new(TypedExpr {
                    id: format!("{}.{id}", expr.id),
                    span: expr.span.clone(),
                    ty: self.shapes.atom(atom),
                    kind: ExprKind::Atom(atom.to_owned()),
                })
            };
            let (timeout, after) = after
                .unwrap_or_else(|| (literal("duration", "infinity"), literal("parked", "nil")));
            self.record_capability(Capability::ACTOR_WAIT, "receive after");
            return Ok((
                after.ty,
                ExprKind::ActorWait {
                    timeout,
                    after,
                    timeout_failure,
                },
            ));
        }
        self.record_capability(Capability::ACTOR_CONTEXT, "receive");
        self.record_capability(Capability::SELECTIVE_RECEIVE, "receive");
        let select = |analyzer: &mut Self, ty| {
            let subject = TypedExpr {
                id: format!("{}.incoming", expr.id),
                span: expr.span.clone(),
                ty,
                kind: ExprKind::ActorMessage,
            };
            analyzer.match_clauses(
                vec![subject],
                clauses,
                caller,
                params,
                MatchFailure::Receive,
            )
        };
        let (mut matched, mut kind) = select(self, message_layout.expect("known mailbox layout"))?;
        // A server or ETS refinement can expose a new sender after the
        // previous mailbox was computed. Without a matching arm or timeout
        // this pass has no result type for consumers. Try the current sends
        // too. Keep the prior approximation for recursive mailbox fields
        // whenever it already supplies a result.
        if after.is_none()
            && matches!(&kind, ExprKind::Case { clauses, .. } if clauses.is_empty())
            && let Some(previous) = self.actor_message
            && !self.observed_messages.is_empty()
        {
            let messages = std::iter::once((previous, None)).chain(self.observed_messages.tagged());
            let joined = self.shapes.union_with_tags(messages);
            let current = self.shapes.parameter(joined);
            if current.canonical_key() != previous.canonical_key() {
                (matched, kind) = select(self, current)?;
            }
        }
        let ExprKind::Case { clauses, .. } = &kind else {
            unreachable!()
        };
        let possible = clauses
            .iter()
            .map(|clause| &clause.body)
            .chain(after.iter().map(|(_, result)| result.as_ref()))
            .filter(|body| !body.diverges())
            .map(|body| (body.ty, body.first_tuple_atom()))
            .collect::<Vec<_>>();
        let ty = if possible.is_empty() {
            Type::ATOM
        } else {
            self.shapes.union_with_tags(possible)
        };
        let matcher = Box::new(TypedExpr {
            id: format!("{}.clauses", expr.id),
            span: expr.span.clone(),
            ty: matched,
            kind,
        });
        Ok((
            ty,
            ExprKind::ActorReceive {
                matcher,
                after,
                timeout_failure,
            },
        ))
    }
}
