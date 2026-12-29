use crate::analysis::Capability;
use crate::shapes::Shape;

pub enum ReplyTag {
    Reference,
    AliasList,
    Plain,
}

pub struct ReplyRoute {
    pub input: Type,
    pub message: Type,
    pub tag: ReplyTag,
}

use super::{Analyzer, Diagnostic, ExprKind, Type, TypedExpr};

pub struct ServerReply {
    pub from: TypedExpr,
    pub value: TypedExpr,
    pub routes: Vec<ReplyRoute>,
    pub label: &'static str,
}

impl Analyzer<'_> {
    pub(in crate::analysis) fn server_reply(
        &mut self,
        from: TypedExpr,
        value: TypedExpr,
        label: &'static str,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        self.require_sendable(&value)?;
        let mut routes = Vec::new();
        for member in self.shapes.alternatives(&from.ty).to_vec() {
            let (tag, wire) = if let Some(kind) = self.server_call_kind(member) {
                let tag = if kind == super::RequestKind::AliasCall {
                    ReplyTag::AliasList
                } else {
                    ReplyTag::Reference
                };
                (tag, self.server_reply_tag(kind))
            } else if let Some(Shape::Tuple(fields)) = self.shapes.get(member)
                && let [pid, key] = fields.as_slice()
                && matches!(self.shapes.get(*pid), Some(Shape::ActorPid))
                && key.is_atom()
            {
                (ReplyTag::Plain, *key)
            } else {
                continue;
            };
            let message = self.shapes.tuple(vec![wire, value.ty]);
            self.observed_messages.insert((message, None));
            routes.push(ReplyRoute {
                input: member,
                message,
                tag,
            });
        }
        self.servers.observed_replies.insert(value.ty);
        self.record_capability(Capability::GEN_SERVER, label);
        Ok((
            Type::ATOM,
            ExprKind::GenServerReply(Box::new(ServerReply {
                from,
                value,
                routes,
                label,
            })),
        ))
    }
}
