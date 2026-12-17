//! Reuse a caught source trace when erlang:raise/3 changes the reason.
//! The class and stack can both be variables. Matching a type alone
//! cannot establish that a list still denotes this handler's stack.
use super::{
    Adapter, Analyzer, Diagnostic, ExprKind, FunctionId, Pattern, PatternNode, Span, TransferKind,
    Type, TypedExpr,
};

pub enum RaiseOrigin {
    Call(FunctionId),
    Caught,
}

#[derive(Default, Clone, Copy)]
pub(super) struct CaughtBindings {
    class: Option<(u32, &'static str)>,
    stack: Option<u32>,
}

impl CaughtBindings {
    pub(super) fn bind_class(&mut self, pattern: &Pattern, class: &TypedExpr) {
        if let PatternNode::Variable {
            version: Some(version),
        } = pattern.node
            && let ExprKind::Atom(atom) = &class.kind
        {
            let tag = match atom.as_str() {
                "throw" => "throw",
                "exit" => "exit",
                "error" => "error",
                _ => unreachable!("catch subjects have a known class"),
            };
            self.class = Some((version, tag));
        }
    }

    fn is_stack(&self, value: &TypedExpr) -> bool {
        match value.kind {
            ExprKind::TryStacktrace { stop_before: None } => true,
            ExprKind::Variable(version) => self.stack == Some(version),
            _ => false,
        }
    }
}

impl Analyzer<'_> {
    pub(super) fn trace_binding<T>(
        &mut self,
        pattern: &Pattern,
        value: &TypedExpr,
        body: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let saved = self.caught_bindings;
        if let PatternNode::Variable {
            version: Some(version),
        } = pattern.node
            && self.caught_bindings.is_stack(value)
        {
            self.caught_bindings.stack = Some(version);
        }
        let result = body(self);
        self.caught_bindings = saved;
        result
    }

    pub(super) fn reraise(
        &mut self,
        args: Vec<TypedExpr>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let Ok([class, reason, stack]): Result<[_; 3], _> = args.try_into() else {
            unreachable!("resolved erlang.raise/3 arity");
        };
        if self.caught_stack_depth != Some(self.stack.len())
            || !self.caught_bindings.is_stack(&stack)
        {
            return Err(self.reject(
                "EXN-UNSUPPORTED",
                "erlang.raise/3 requires the current caught stacktrace",
                &stack.span,
            ));
        }
        let tag = match &class.kind {
            ExprKind::Atom(atom) => Some(atom.as_str()),
            ExprKind::Variable(version) => self
                .caught_bindings
                .class
                .filter(|(binding, _)| version == binding)
                .map(|(_, tag)| tag),
            _ => None,
        };
        let transfer = match tag {
            Some("error") => {
                if !super::can_retain_exception_term(&self.shapes, self.target, reason.ty) {
                    return Err(self.reject(
                        "EXN-TYPE",
                        "cannot retain this error reason across a catch",
                        &reason.span,
                    ));
                }
                self.record_capability("erlang-error", "erlang.raise/3");
                return Ok((
                    Type::ATOM,
                    ExprKind::ErlangRaise {
                        reason: Box::new(reason),
                        origin: Some(RaiseOrigin::Caught),
                    },
                ));
            }
            Some("exit") => TransferKind::Exit,
            Some("throw") => TransferKind::Throw,
            _ => {
                return Err(self.reject(
                    "EXN-UNSUPPORTED",
                    "erlang.raise/3 requires a known exception class",
                    &class.span,
                ));
            }
        };
        // Keep the sendability and borrowed-handle checks of exit and throw.
        let (ty, mut kind) = self.lower_adapter(Adapter::Transfer(transfer), vec![reason], span)?;
        let ExprKind::Transfer(_, _, origin) = &mut kind else {
            unreachable!("lowered transfer");
        };
        *origin = Some(RaiseOrigin::Caught);
        Ok((ty, kind))
    }
}
