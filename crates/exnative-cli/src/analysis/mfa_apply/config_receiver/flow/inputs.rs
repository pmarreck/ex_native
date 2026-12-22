//! Resolve bound inputs and attach source locations to atom writes
//! before a projection or a helper call can lose them.
#[cfg(feature = "independent")]
use super::Source;
use super::{ExprKind, Sources, Trace, TypedExpr};
#[cfg(feature = "independent")]
use crate::analysis::{CatchReason, TransferKind, catch::Handled};
use std::collections::BTreeMap;

#[cfg(feature = "independent")]
pub(super) type Transfers = BTreeMap<TransferKind, Sources>;

#[cfg(feature = "independent")]
#[derive(Default)]
pub(super) struct Protected {
    value: Sources,
    reason: Sources,
    pub(super) escaping: Transfers,
}

impl<'a> Trace<'a, '_> {
    pub(super) fn literal(&self, expr: &'a TypedExpr) -> Option<&'a TypedExpr> {
        match &expr.kind {
            ExprKind::Map(_) | ExprKind::List { .. } => Some(expr),
            #[cfg(feature = "independent")]
            ExprKind::ActorCallback => self.callback,
            #[cfg(feature = "independent")]
            // Keep the getter identity across a local binding. Its operands
            // have already run and must not be visited again at the store.
            ExprKind::ListAccess(crate::analysis::ListAccess::Head, _) if self.writes.is_some() => {
                Some(expr)
            }
            #[cfg(feature = "independent")]
            ExprKind::Integer(_) if self.writes.is_some() || !self.paths.leading.is_empty() => {
                Some(expr)
            }
            #[cfg(feature = "independent")]
            ExprKind::CaseValue { .. }
            | ExprKind::KeywordGet { .. }
            | ExprKind::ListEndpoint { .. }
            | ExprKind::Call(..)
            | ExprKind::TailCall { .. }
                if self.endpoints.contains_key(&std::ptr::from_ref(expr)) =>
            {
                Some(expr)
            }
            #[cfg(feature = "independent")]
            ExprKind::Case { .. } | ExprKind::Cond(_) | ExprKind::Block(_)
                if self.shapes.is_list_domain(expr.ty)
                    || ((self.writes.is_some() || !self.paths.leading.is_empty())
                        && expr.ty.is_integer()) =>
            {
                Some(expr)
            }
            #[cfg(feature = "independent")]
            ExprKind::ActorSelf | ExprKind::MapPut { .. } | ExprKind::EnvRead { .. } => Some(expr),
            // Keep boxed addresses available through a let binding.
            #[cfg(feature = "independent")]
            ExprKind::Tuple(fields)
                if fields.iter().any(|field| {
                    field.ty.is_atom() || matches!(field.kind, ExprKind::ActorSelf)
                }) =>
            {
                Some(expr)
            }
            #[cfg(feature = "independent")]
            ExprKind::Call(id, _)
                if self.functions.get(id).is_some_and(|f| f.native_keyword_put) =>
            {
                Some(expr)
            }
            ExprKind::Case { .. }
                if super::super::variants::environments(self.shapes, expr).is_some() =>
            {
                Some(expr)
            }
            ExprKind::Variable(version) => self.literals.get(version).copied(),
            ExprKind::Tuple(_) if self.captures.contains_key(&std::ptr::from_ref(expr)) => {
                Some(expr)
            }
            _ => None,
        }
    }

    // Local applications use the literal capture table. A closure sent
    // through a system request also needs a transportable environment
    // whose fields can be resolved against the sender's parameters.
    pub(super) fn closure(
        &mut self,
        expr: &'a TypedExpr,
        fields: &'a [TypedExpr],
        vars: &BTreeMap<u32, Sources>,
        subjects: &[Sources],
    ) -> Sources {
        let captures: Vec<_> = fields
            .iter()
            .map(|v| self.visit(v, vars, subjects))
            .collect();
        let result = Sources::from([super::Source::Unknown]);
        #[cfg(feature = "independent")]
        let mut result = result;
        #[cfg(feature = "independent")]
        for (index, sources) in captures.iter().enumerate() {
            result.extend(super::super::sources::tuple_field(
                index,
                Some(expr.ty.canonical_key()),
                sources.clone(),
            ));
        }
        self.captures.insert(std::ptr::from_ref(expr), captures);
        result
    }

    pub(super) fn visit(
        &mut self,
        expr: &'a TypedExpr,
        vars: &BTreeMap<u32, Sources>,
        subjects: &[Sources],
    ) -> Sources {
        #[cfg(feature = "independent")]
        if let ExprKind::GenServerInput(index) = &expr.kind
            && let Some(inputs) = &self.replacement
        {
            return inputs
                .get(*index)
                .cloned()
                .unwrap_or_else(|| Sources::from([Source::Unknown]));
        }
        #[cfg(feature = "independent")]
        match &expr.kind {
            ExprKind::TryValue => return self.protected.value.clone(),
            ExprKind::TryReason => return self.protected.reason.clone(),
            ExprKind::Transfer(kind, payload, _) => {
                let reason = self.visit(payload, vars, subjects);
                self.protected
                    .escaping
                    .entry(*kind)
                    .or_default()
                    .extend(reason);
                return Sources::new();
            }
            ExprKind::TryHandle {
                body,
                success,
                rescues,
                caught,
            } => {
                // Only transfers from the protected body reach these
                // handlers. A handler or else clause can itself throw.
                let parent = std::mem::take(&mut self.protected.escaping);
                let value = self.visit(body, vars, subjects);
                let reasons = std::mem::replace(&mut self.protected.escaping, parent);
                let mut result = Sources::new();
                if let Some(normal) = success {
                    let prior = std::mem::replace(&mut self.protected.value, value);
                    result = self.visit(normal, vars, subjects);
                    self.protected.value = prior;
                }
                for rescue in rescues {
                    result.extend(self.visit(&rescue.body, vars, subjects));
                }
                for (kind, handler) in caught {
                    let reason = match kind {
                        CatchReason::Transfer(tag) => reasons.get(tag).cloned().unwrap_or_default(),
                        CatchReason::Error(_) => Sources::from([Source::Unknown]),
                    };
                    let prior = std::mem::replace(&mut self.protected.reason, reason);
                    result.extend(self.visit(handler, vars, subjects));
                    self.protected.reason = prior;
                }
                // Use the same exhaustiveness decision as type inference.
                let handled = Handled::default().protected(caught);
                for (kind, origins) in reasons {
                    if !handled.covers(kind) {
                        self.protected
                            .escaping
                            .entry(kind)
                            .or_default()
                            .extend(origins);
                    }
                }
                return result;
            }
            _ => (),
        }
        let result = self.trace(expr, vars, subjects);
        #[cfg(feature = "independent")]
        if let ExprKind::Variable(version) = expr.kind
            && let Some(assigned) = self.literals.get(&version)
            && let Some(ty) = self.endpoints.get(&std::ptr::from_ref(*assigned))
        {
            self.endpoints.insert(std::ptr::from_ref(expr), ty.clone());
        }
        #[cfg(feature = "independent")]
        if self.writes.is_some() && expr.ty.is_atom() {
            return result
                .into_iter()
                .map(|v| match v {
                    Source::Literal(name) => self.stored_atom(expr, name),
                    Source::Unknown => Source::Stored(expr.ty.canonical_key(), None),
                    other => other.atom_projection(expr.ty.canonical_key()),
                })
                .collect();
        }
        result
    }
    #[cfg(feature = "independent")]
    pub(super) fn stored_atom(&self, expr: &TypedExpr, name: String) -> Source {
        let (line, column) = self
            .tuple_sites
            .and_then(|sites| sites.token(&expr.id, &expr.span, &name))
            .unwrap_or((expr.span.line as usize, expr.span.column as usize));
        Source::Stored(
            expr.ty.canonical_key(),
            Some(Box::new(crate::analysis::app_env::WrittenAtom {
                map_default: None,
                name,
                file: expr.span.file.clone(),
                line,
                column,
            })),
        )
    }
}
