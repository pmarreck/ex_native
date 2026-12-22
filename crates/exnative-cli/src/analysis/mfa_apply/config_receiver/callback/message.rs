//! A send to self precedes the adjacent receive, but an older message
//! could win. Keep its tag as a proof obligation until all reachable
//! senders (including those in other processes) have been lowered.
use super::{Analyzer, CallbackInput, CallbackValue, ExprKind, TypedExpr, fetch};
use crate::analysis::Program;
use crate::diagnostic::Diagnostic;
use crate::wire::{Expr, Node, PatternNode};

impl Analyzer<'_> {
    pub(in super::super) fn received_callback(
        &self,
        previous: &TypedExpr,
        rhs: &Expr,
        value: &TypedExpr,
    ) -> Option<CallbackInput> {
        let ExprKind::ActorSend {
            pid,
            value: sent,
            options: None,
        } = &previous.kind
        else {
            return None;
        };
        let ExprKind::Tuple(items) = &sent.kind else {
            return None;
        };
        let [tag, payload] = items.as_slice() else {
            return None;
        };
        let ExprKind::Atom(name) = &tag.kind else {
            return None;
        };
        if !matches!(pid.kind, ExprKind::ActorSelf) {
            return None;
        }
        // Check the original pattern. Lowering can fold the tag test
        // into a layout test or omit it for a single message shape.
        let Node::Receive {
            clauses,
            timeout: None,
            ..
        } = &rhs.node
        else {
            return None;
        };
        let [clause] = clauses.as_slice() else {
            return None;
        };
        let [pattern] = clause.patterns.as_slice() else {
            return None;
        };
        let PatternNode::Tuple { items } = &pattern.node else {
            return None;
        };
        let [head, tail] = items.as_slice() else {
            return None;
        };
        let PatternNode::Literal { value: label } = &head.node else {
            return None;
        };
        let PatternNode::Variable {
            version: Some(version),
        } = tail.node
        else {
            return None;
        };
        if !clause.guards.is_empty() || !matches!(&label.node, Node::Atom {value,..} if value==name)
        {
            return None;
        }
        let ExprKind::ActorReceive { matcher, .. } = &value.kind else {
            return None;
        };
        let ExprKind::Case { clauses, .. } = &matcher.kind else {
            return None;
        };
        let [branch] = clauses.as_slice() else {
            return None;
        };
        let (map, key, _) = fetch::operands(&branch.body)?;
        if !matches!(map.kind,ExprKind::Variable(v) if v==version) {
            return None;
        }
        let CallbackValue::Map(cell) = self.callback_value(payload)? else {
            return None;
        };
        Some(CallbackInput::Value(CallbackValue::Received(
            cell,
            key.ty.canonical_key(),
            name.clone(),
        )))
    }
}

impl Program {
    pub(in super::super) fn verify_callback_messages(&mut self) -> Result<(), Diagnostic> {
        let required = std::mem::take(&mut self.local_dispatch.callback_tags);
        if required.is_empty() {
            return Ok(());
        }
        let mut unique = std::collections::BTreeMap::new();
        let mut unknown = false;
        for function in self.functions.values() {
            function.body.walk(&mut |expr| match &expr.kind {
                ExprKind::ActorSend { value, .. } => match value.first_tuple_atom() {
                    Some(tag) if required.contains_key(tag) => {
                        *unique.entry(tag).or_insert(0usize) += 1;
                    }
                    Some(_) => (),
                    None => unknown = true,
                },
                ExprKind::ActorTimer(timer) if timer.message.is_some() => unknown = true,
                // A plain GenServer.reply({pid, atom}, value) is also
                // a sender. Protocol replies carry references instead.
                ExprKind::GenServerReply(reply)
                    if reply
                        .routes
                        .iter()
                        .any(|route| matches!(route.tag, crate::analysis::ReplyTag::Plain)) =>
                {
                    unknown = true
                }
                // Monitor and exit signals have other arities.
                ExprKind::GenServerRequest(request)
                    if required.contains_key(request.kind.tag()) =>
                {
                    unknown = true
                }
                _ => (),
            });
        }
        for (name, error) in required {
            if unknown || unique.get(name.as_str()) != Some(&1) {
                return Err(error);
            }
        }
        Ok(())
    }
}
