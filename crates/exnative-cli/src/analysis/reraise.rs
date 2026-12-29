//! Reuse a caught source trace when erlang:raise/3 changes the reason.
//! The class and stack can both be variables. Matching a type alone
//! cannot establish that a list still denotes this handler's stack.
use super::{
    Adapter, Analyzer, Diagnostic, ExprKind, FunctionId, Pattern, PatternNode, Span, TransferKind,
    Type, TypedExpr,
};
use crate::analysis::Capability;

pub enum RaiseOrigin {
    Call(FunctionId),
    Caught,
    /// The error reason is the unmodified binding of this catch clause.
    Forwarded,
}

impl ExprKind {
    /// Whether this expression itself reads the caught error: for its stack,
    /// or to raise it again with another reason.
    pub(crate) fn reads_caught_error(&self) -> bool {
        matches!(self, Self::TryStacktrace { .. }) || self.raises_caught_error()
    }

    pub(crate) fn raises_caught_error(&self) -> bool {
        matches!(
            self,
            Self::Transfer(_, _, Some(RaiseOrigin::Caught))
                | Self::ErlangRaise {
                    origin: Some(RaiseOrigin::Caught | RaiseOrigin::Forwarded),
                    ..
                }
                | Self::RaiseException {
                    origin: Some(RaiseOrigin::Caught),
                    ..
                }
                | Self::RaiseKeyError {
                    origin: Some(RaiseOrigin::Caught),
                    ..
                }
        )
    }
}

#[derive(Default)]
pub(super) struct CaughtBindings {
    #[cfg(feature = "independent")]
    pub(super) assertion: Option<u32>,
    class: Option<(u32, &'static str)>,
    reasons: Vec<u32>,
    pub(super) forwards: bool,
    stack: Option<u32>,
}

impl CaughtBindings {
    pub(super) fn bind_catch(&mut self, patterns: &[Pattern], class: &TypedExpr) {
        self.class = None;
        self.reasons.clear();
        if matches!(&class.kind, ExprKind::Atom(tag) if tag == "error") {
            self.bind_reason(&patterns[1]);
        }
        if let PatternNode::Variable {
            version: Some(version),
        } = patterns[0].node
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

    // Only variables naming the complete reason qualify. A variable
    // inside a tuple pattern names just one component.
    fn bind_reason(&mut self, pattern: &Pattern) {
        match &pattern.node {
            PatternNode::Variable { version: Some(id) } => self.reasons.push(*id),
            PatternNode::Alias { left, right } => {
                self.bind_reason(left);
                self.bind_reason(right);
            }
            _ => {}
        }
    }

    fn is_reason(&self, value: &TypedExpr) -> bool {
        matches!(value.kind, ExprKind::Variable(id) if self.reasons.contains(&id))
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
        let stack = self.caught_bindings.stack;
        let reasons = self.caught_bindings.reasons.len();
        if self.caught_bindings.is_reason(value) {
            self.caught_bindings.bind_reason(pattern);
        }
        if let PatternNode::Variable {
            version: Some(version),
        } = pattern.node
            && self.caught_bindings.is_stack(value)
        {
            self.caught_bindings.stack = Some(version);
        }
        let result = body(self);
        self.caught_bindings.stack = stack;
        self.caught_bindings.reasons.truncate(reasons);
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
                // A catch variable is immutable. Reuse its original exception
                // and report, including non-atom reasons such as {:badmatch, v}.
                if self.caught_bindings.is_reason(&reason) {
                    self.caught_bindings.forwards = true;
                    self.record_capability(Capability::ERLANG_ERROR, "erlang.raise/3");
                    return Ok((
                        Type::ATOM,
                        ExprKind::ErlangRaise {
                            reason: Box::new(reason),
                            origin: Some(RaiseOrigin::Forwarded),
                        },
                    ));
                }
                // A struct raised again must still reach rescue as its original
                // exception class. Only replace the cause on the caught stack.
                let reason = if matches!(
                    self.shapes.get(reason.ty),
                    Some(super::Shape::Struct { .. })
                ) {
                    match self.exception_struct_raise_at(
                        reason,
                        span,
                        Some(RaiseOrigin::Caught),
                        false,
                    )? {
                        Ok(raised) => return Ok(raised),
                        Err(raw) => raw,
                    }
                } else {
                    reason
                };
                if !super::can_retain_exception_term(&self.shapes, self.target, reason.ty) {
                    return Err(self.reject(
                        "EXN-TYPE",
                        "cannot retain this error reason across a catch",
                        &reason.span,
                    ));
                }
                self.record_capability(Capability::ERLANG_ERROR, "erlang.raise/3");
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

// Kernel.Utils.raise/1 calls exception/1 with empty options for a module
// atom. Resolve the owner as for a remote capture, keeping its expression
// for configuration analysis and for effects before the constructor runs.
impl Analyzer<'_> {
    pub(super) fn exception_module(
        &mut self,
        owner: TypedExpr,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        #[cfg(feature = "independent")]
        self.check_configured_operand(&owner)?;
        let module = self.known_dispatch_atom(&owner).ok_or_else(|| {
            self.reject(
                "EXN-TYPE-UNRESOLVED",
                "exception/1 needs a statically resolved module",
                &owner.span,
            )
        })?;
        if self.receiver_conflict(&module, "exception", 1) {
            return Err(self.reject(
                "EXN-CALL",
                format!("no native exception/1 for {module}"),
                &owner.span,
            ));
        }
        let target = FunctionId::new(self.project.module_id(&module).as_ref(), "exception", 1);
        let adapter = self.resolve_call(&target, true, span)?;
        let options = TypedExpr {
            id: format!("{}.options", owner.id),
            span: span.clone(),
            ty: self.shapes.list(None),
            kind: ExprKind::List {
                items: Vec::new(),
                tail: None,
            },
        };
        let (ty, kind) = self.lower_call(target, adapter, vec![options], span)?;
        let exception = TypedExpr {
            id: format!("{}.exception", owner.id),
            span: span.clone(),
            ty,
            kind,
        };
        Ok(self.single_module_dispatch(vec![owner], exception))
    }
}
