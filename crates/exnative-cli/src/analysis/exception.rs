//! Exception structs passed to erlang:error/1.
//!
//! `raise Module, fields` builds an exception struct and passes it to
//! erlang:error/1. Elixir keeps such a reason as the exception itself
//! (Exception.normalize/3) and reports it as `** (Module) message`, with the
//! message from Module.message/1 after Exception.blame/3 has applied any
//! Module.blame/2. A KeyError struct is reported by the runtime's KeyError
//! formatting, including the hint of KeyError.blame/2. Other exception
//! structs retain their value for the native formatter or source message/1.
//! Actor callbacks run at the raise site while the process is available.
//!
//! In actor builds, a raised struct can also be a process's exit reason.
//! A `catch :error` clause catches the struct itself, as BEAM does. Modules
//! with their own blame/2 and reasons that may be exceptions without a known
//! module are rejected until supported.

use super::catch::Effects;
use super::pattern::{CaseClause, MatchCheck, MatchFailure, MatchStep};
use super::{
    Analyzer, ChardataMode, ExprKind, FunctionId, MatchException, Projection, RescueMessage, Shape,
    Target, Type, TypedExpr,
};
use super::{BuiltinMessage, CanonicalTypes, RaisedMessage, RawErrorKind};
use crate::analysis::Capability;
use crate::diagnostic::{Diagnostic, Span};
use std::collections::BTreeSet;

#[cfg(feature = "independent")]
mod assertion;

pub(super) const UNICODE_CONVERSION_ERROR: &str = "UnicodeConversionError";

pub(super) fn unicode_conversion_mode(kind: &ExprKind) -> Option<ChardataMode> {
    match kind {
        ExprKind::ChardataToBinary { mode, .. } if *mode != ChardataMode::Io => Some(*mode),
        ExprKind::Filename(operation, args) if operation.converts_path_terms(args) => {
            Some(ChardataMode::Binary)
        }
        ExprKind::StringToCharlist(_) | ExprKind::SystemEnv { .. } => Some(ChardataMode::Charlist),
        _ => None,
    }
}

/// Use the same formatter when a raised struct escapes or is rescued.
fn builtin_message(
    shapes: &super::Shapes,
    class: &str,
    fields: &[(String, Type)],
) -> Option<BuiltinMessage> {
    let field = |name: &str| {
        fields
            .iter()
            .enumerate()
            .find_map(|(index, (key, ty))| (key == name).then_some((index, *ty)))
    };
    match class {
        "ExUnit.AssertionError" => {
            let (index, ty) = field("message")?;
            for key in ["left", "right", "expr", "args", "doctest"] {
                if shapes.singleton_atom(field(key)?.1) != Some("ex_unit_no_meaningful_value") {
                    return None;
                }
            }
            ty.is_binary().then_some(BuiltinMessage::Assertion(index))
        }
        "RuntimeError" | "ArgumentError" | "ArithmeticError" | "SystemLimitError"
        | "Regex.CompileError" | "Enum.EmptyError" => {
            let (index, ty) = field("message")?;
            ty.is_binary().then_some(BuiltinMessage::BinaryField(index))
        }
        "Protocol.UndefinedError" => {
            let (protocol, p) = field("protocol")?;
            let (description, d) = field("description")?;
            let value = field("value")?;
            // The scalar forms use ordinary inspection. A struct may
            // have its own Inspect implementation and needs its callback.
            let kind = if value.1.is_atom() {
                "Atom"
            } else if value.1.is_integer() {
                "Integer"
            } else if value.1.is_float() {
                "Float"
            } else if value.1.is_bit_sequence() {
                "BitString"
            } else {
                match shapes.get(value.1) {
                    Some(Shape::Tuple(_)) => "Tuple",
                    Some(Shape::Map(..)) => "Map",
                    Some(Shape::ActorPid) => "PID",
                    Some(Shape::TcpSocket | Shape::UdpSocket) => "Port",
                    Some(Shape::ActorReference | Shape::BinaryPatternReference) => "Reference",
                    Some(
                        Shape::Function { .. }
                        | Shape::Closure { .. }
                        | Shape::StreamIterate { .. }
                        | Shape::StreamUnfold { .. }
                        | Shape::StreamResource { .. },
                    ) => "Function",
                    Some(
                        Shape::List(_)
                        | Shape::ListPrefix { .. }
                        | Shape::ImproperCons { .. }
                        | Shape::ImproperList { .. },
                    ) => "List",
                    _ => return None,
                }
            };
            (p.is_atom() && d.is_binary()).then_some(BuiltinMessage::Protocol {
                protocol,
                description,
                value,
                kind,
            })
        }
        "UndefinedFunctionError" => {
            let (message, ty) = field("message")?;
            if ty.is_binary() {
                return Some(BuiltinMessage::BinaryField(message));
            }
            let (module, m) = field("module")?;
            let (function, f) = field("function")?;
            let (arity, a) = field("arity")?;
            let (reason, r) = field("reason")?;
            (shapes.singleton_atom(ty) == Some("nil")
                && m.is_atom()
                && f.is_atom()
                && shapes
                    .alternatives(&a)
                    .iter()
                    .all(|&ty| ty.is_integer() || shapes.singleton_atom(ty) == Some("nil"))
                && r.is_atom())
            .then_some(BuiltinMessage::UndefinedFunction(
                [module, function, arity, reason],
                a,
            ))
        }
        "CondClauseError" => Some(BuiltinMessage::CondClause),
        "ErlangError" => {
            let reason = field("reason")?;
            (shapes.singleton_atom(reason.1) == Some("nil") || reason.1.is_binary()).then_some(
                BuiltinMessage::Erlang {
                    original: field("original")?,
                    reason,
                },
            )
        }
        "BadBooleanError" => {
            let (operator, ty) = field("operator")?;
            ty.is_atom().then_some(BuiltinMessage::BadBoolean {
                operator,
                term: field("term")?,
            })
        }
        "BadArityError" | "KeyError" => None,
        class => {
            let kind = MatchException::from_class(class)?;
            let (index, ty) = field("term")?;
            Some(BuiltinMessage::MatchField(kind, index, ty))
        }
    }
}

impl Analyzer<'_> {
    pub(super) fn erlang_binding(
        &mut self,
        effects: &Effects,
        span: &Span,
    ) -> Result<(Type, RescueMessage), Diagnostic> {
        let mut terms: CanonicalTypes = effects
            .errors
            .iter()
            .filter_map(|kind| match kind {
                RawErrorKind::Term(ty) => Some(ty.ty()),
                _ => None,
            })
            .collect();
        terms.insert(Type::ATOM);
        let original = self.shapes.union(terms);
        if !super::can_retain_exception_term(&self.shapes, self.target, original) {
            return Err(self.reject(
                "EXN-TYPE",
                "the ErlangError reason cannot cross this rescue boundary",
                span,
            ));
        }
        let nil = self.shapes.atom("nil");
        let ty =
            self.exception_fields_shape("ErlangError", [("original", original), ("reason", nil)]);
        Ok((ty, RescueMessage::Erlang(original)))
    }

    // ErlangError accepts raw Erlang reasons. Its binding sees the
    // normalized class, while an explicit struct of that class must
    // still be eligible for later clauses.
    pub(super) fn erlang_rescue_classes(&self, effects: &Effects) -> Vec<String> {
        let mut classes = effects.raw_classes.clone();
        if effects.raised.contains_key("ErlangError") {
            classes.insert("ErlangError");
        }
        for error in &effects.errors {
            match error {
                RawErrorKind::Match(kind, _) => {
                    classes.insert(kind.class());
                }
                RawErrorKind::BadBoolean(_) => {
                    classes.insert("BadBooleanError");
                }
                RawErrorKind::Term(_) => {
                    classes.insert("ErlangError");
                }
                _ => {}
            }
        }
        let atoms = [
            ("badarg", "ArgumentError"),
            ("badarith", "ArithmeticError"),
            ("system_limit", "SystemLimitError"),
            ("undef", "UndefinedFunctionError"),
            ("function_clause", "FunctionClauseError"),
            ("cond_clause", "CondClauseError"),
        ];
        for ty in effects.raw_atoms.iter() {
            if let Some(names) = self.shapes.exact_atoms(ty) {
                for name in names {
                    classes.insert(
                        atoms
                            .iter()
                            .find(|(atom, _)| *atom == name)
                            .map_or("ErlangError", |(_, class)| *class),
                    );
                }
            } else {
                classes.insert("ErlangError");
                classes.extend(atoms.map(|(_, class)| class));
            }
        }
        if classes.is_empty() {
            classes.insert("ErlangError");
        }
        classes.into_iter().map(str::to_owned).collect()
    }

    /// Exception.message/1 for a union of one module's exception layouts.
    /// Dispatch each concrete layout exactly as a single struct, including
    /// built-in messages for terms whose types differ between variants.
    fn exception_message_variants(
        &mut self,
        value: TypedExpr,
        members: &[Type],
        span: &Span,
        adapter_name: &'static str,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let subject = |ty, steps| TypedExpr {
            id: format!("{}.exception_variant", value.id),
            span: value.span.clone(),
            ty,
            kind: ExprKind::CaseValue { subject: 0, steps },
        };
        let mut clauses = Vec::with_capacity(members.len());
        for (member, &ty) in members.iter().enumerate() {
            let projected = subject(ty, vec![MatchStep::Variant(0)]);
            let (ty, kind) = self.exception_message_adapter(projected, span, adapter_name)?;
            clauses.push(CaseClause {
                checks: vec![MatchCheck::Variant {
                    value: subject(value.ty, Vec::new()),
                    member,
                    id: 0,
                }],
                bindings: Vec::new(),
                guards: Vec::new(),
                body: TypedExpr {
                    id: format!("{}.exception_message.{member}", value.id),
                    span: span.clone(),
                    ty,
                    kind,
                },
            });
        }
        Ok(self.case_expression(vec![value], clauses, true, MatchFailure::Unreachable))
    }

    /// Lowers Exception.message/1 for the exception structs native programs
    /// support. Kept out of lower_adapter to bound its stack frame.
    pub(super) fn exception_message_adapter(
        &mut self,
        value: TypedExpr,
        span: &Span,
        adapter_name: &'static str,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        // Only the original binding in this handler can reuse the deferred
        // report. A struct update or a nested rescue may have the same type
        // but a different expression, arguments or mailbox.
        #[cfg(feature = "independent")]
        if let ExprKind::Variable(version) = value.kind
            && self.caught_stack_depth == Some(self.stack.len())
            && self.caught_bindings.assertion == Some(version)
            && !self.definitions.contains_key(&FunctionId::new(
                "ExUnit.AssertionError",
                "message",
                1,
            ))
        {
            return Ok((
                Type::Binary,
                ExprKind::BuiltinExceptionMessage(BuiltinMessage::CaughtAssertion, Box::new(value)),
            ));
        }
        let unsupported = || {
            self.reject(
                "EXN-TYPE",
                "Exception.message/1 requires a supported exception struct",
                &value.span,
            )
        };
        if let Some(Shape::Union(members)) = self.shapes.get(value.ty) {
            let Some(Shape::Struct { module, .. }) = self.shapes.get(members[0]) else {
                return Err(unsupported());
            };
            if !members.iter().all(|&member| {
                matches!(
                    self.shapes.get(member),
                    Some(Shape::Struct { module: variant, fields, .. })
                        if variant == module
                            && fields.iter().any(|(field, _)| field == "__exception__")
                )
            }) {
                return Err(unsupported());
            }
            let members = members.clone();
            return self.exception_message_variants(value, &members, span, adapter_name);
        }
        let Some(Shape::Struct { module, fields, .. }) = self.shapes.get(value.ty) else {
            return Err(unsupported());
        };
        if module == "Elixir.FunctionClauseError" {
            let positions: Option<Vec<_>> = [
                ("module", Type::is_atom as fn(Type) -> bool),
                ("function", Type::is_atom),
                ("arity", Type::is_integer),
                ("args", Type::is_atom),
            ]
            .into_iter()
            .map(|(name, accepts)| {
                fields.iter().position(|(field, actual)| {
                    field == name
                        && (accepts(*actual)
                            || (name == "arity"
                                && self.shapes.alternatives(actual).iter().all(|&t| {
                                    t.is_integer() || self.shapes.singleton_atom(t) == Some("nil")
                                })))
                })
            })
            .collect();
            let fields: [usize; 4] = positions
                .ok_or_else(unsupported)?
                .try_into()
                .expect("function clause message uses four fields");
            self.record_capability(Capability::FUNCTION_CLAUSE_MESSAGE, adapter_name);
            return Ok((
                Type::Binary,
                ExprKind::FunctionClauseMessage {
                    exception: Box::new(value),
                    fields,
                },
            ));
        }
        if module == "Elixir.BadArityError" {
            let message = FunctionId::new("BadArityError", "message", 1);
            if self.definitions.contains_key(&message) {
                return self.lower_call(message, None, vec![value], span);
            }
            return Err(unsupported());
        }
        if module == "Elixir.KeyError" {
            let field = |name| {
                fields
                    .iter()
                    .enumerate()
                    .find_map(|(index, (field, ty))| (field == name).then_some((index, *ty)))
            };
            let key = field("key").ok_or_else(unsupported)?;
            let term = field("term").ok_or_else(unsupported)?;
            let message = field("message").ok_or_else(unsupported)?;
            return Ok((
                Type::Binary,
                ExprKind::KeyExceptionMessage {
                    exception: Box::new(value),
                    key,
                    term,
                    message,
                },
            ));
        }
        let class = module.strip_prefix("Elixir.").unwrap_or(module);
        match builtin_message(&self.shapes, class, fields) {
            Some(BuiltinMessage::BinaryField(index)) => Ok((
                fields[index].1,
                ExprKind::Project {
                    value: Box::new(value),
                    projection: Projection::StructField("message".into()),
                },
            )),
            Some(message) => {
                if matches!(message, BuiltinMessage::UndefinedFunction(..)) {
                    self.record_capability(Capability::UNDEFINED_FUNCTION_MESSAGE, adapter_name);
                }
                Ok((
                    Type::Binary,
                    ExprKind::BuiltinExceptionMessage(message, Box::new(value)),
                ))
            }
            None if fields.iter().any(|(field, _)| field == "__exception__") => {
                let module = module.clone();
                self.exception_message_call(&module, value, span)
            }
            None => Err(unsupported()),
        }
    }

    pub(super) fn exception_message_call(
        &mut self,
        module: &str,
        value: TypedExpr,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let name = module.strip_prefix("Elixir.").unwrap_or(module);
        let message = FunctionId::new(name, "message", 1);
        if !self.definitions.contains_key(&message) {
            return Err(self.reject(
                "EXN-UNSUPPORTED",
                format!("Exception.message/1 requires a native {name}.message/1"),
                &value.span,
            ));
        }
        let (ty, kind) = self.lower_call(message, None, vec![value], span)?;
        let ExprKind::Call(target, args) = kind else {
            unreachable!("message/1 is a source definition");
        };
        let nonraising = self.lowered.get(&target).is_some_and(|function| {
            self.nonraising_document(&function.body, &mut BTreeSet::from([target.clone()]))
        });
        // A result that may not be a binary is described as Exception.message/1
        // describes it, which needs the exception value a second time.
        if nonraising && ty.is_binary() {
            return Ok((ty, ExprKind::Call(target, args)));
        }
        let [exception] =
            <[_; 1]>::try_from(args).unwrap_or_else(|_| unreachable!("message/1 has one argument"));
        let argument = TypedExpr {
            id: format!("{}.message_value", exception.id),
            span: exception.span.clone(),
            ty: exception.ty,
            kind: ExprKind::TryValue,
        };
        let call = TypedExpr {
            id: format!("{}.message_call", exception.id),
            span: span.clone(),
            ty,
            kind: ExprKind::Call(target, vec![argument]),
        };
        Ok((
            Type::Binary,
            ExprKind::ExceptionMessage {
                exception: Box::new(exception),
                call: Box::new(call),
            },
        ))
    }

    pub(super) fn string_chars_protocol_error(
        &mut self,
        value: TypedExpr,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let protocol = self.shapes.atom("Elixir.String.Chars");
        let ty = self.exception_fields_shape(
            "Protocol.UndefinedError",
            [
                ("description", Type::Binary),
                ("protocol", protocol),
                ("value", value.ty),
            ],
        );
        let span = value.span.clone();
        let field = |name: &str, ty, kind| TypedExpr {
            id: format!("{}.protocol_error.{name}", value.id),
            span: span.clone(),
            ty,
            kind,
        };
        let fields = vec![
            (
                0,
                field(
                    "exception",
                    self.shapes.atom("true"),
                    ExprKind::Atom("true".into()),
                ),
            ),
            (
                1,
                field("description", Type::Binary, ExprKind::Binary(Vec::new())),
            ),
            (
                2,
                field(
                    "protocol",
                    protocol,
                    ExprKind::Atom("Elixir.String.Chars".into()),
                ),
            ),
            (3, value),
        ];
        let reason = TypedExpr {
            id: "string_chars.protocol_error".into(),
            span: span.clone(),
            ty,
            kind: ExprKind::Struct(fields),
        };
        let (_, raised) = self
            .exception_struct_raise(reason, &span)?
            .unwrap_or_else(|_| unreachable!("protocol failure is an exception struct"));
        Ok((Type::Binary, raised))
    }

    pub(super) fn cleanup_on_error(
        &mut self,
        args: Vec<TypedExpr>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let projected = |subject: usize| TypedExpr {
            id: format!("{}.on_error.{subject}", args[subject].id),
            span: args[subject].span.clone(),
            ty: args[subject].ty,
            kind: ExprKind::CaseValue {
                subject,
                steps: Vec::new(),
            },
        };
        let invoke = |analyzer: &mut Self, fun: TypedExpr| {
            let id = format!("{}.call", fun.id);
            let (ty, kind) = analyzer.invoke_values(&id, span, fun, Vec::new())?;
            Ok::<_, Diagnostic>(TypedExpr {
                id,
                span: span.clone(),
                ty,
                kind,
            })
        };
        let body = invoke(self, projected(0))?;
        let cleanup = invoke(self, projected(1))?;
        let result = TypedExpr {
            id: format!("{}.on_error", args[0].id),
            span: span.clone(),
            ty: body.ty,
            kind: ExprKind::TryAfter {
                body: Box::new(body),
                cleanup: Box::new(cleanup),
                on_error: true,
            },
        };
        let clause = CaseClause {
            checks: Vec::new(),
            bindings: Vec::new(),
            guards: Vec::new(),
            body: result,
        };
        Ok(self.case_expression(args, vec![clause], true, MatchFailure::Unreachable))
    }

    /// Lowers an erlang:error/1 reason that Elixir reports as an exception,
    /// or returns the reason for the ErlangError lowering.
    pub(super) fn exception_struct_raise(
        &mut self,
        reason: TypedExpr,
        span: &Span,
    ) -> Result<Result<(Type, ExprKind), TypedExpr>, Diagnostic> {
        self.exception_struct_raise_with_info(reason, span, false)
    }

    pub(super) fn exception_struct_raise_with_info(
        &mut self,
        reason: TypedExpr,
        span: &Span,
        error_info: bool,
    ) -> Result<Result<(Type, ExprKind), TypedExpr>, Diagnostic> {
        self.exception_struct_raise_at(
            reason,
            span,
            self.source_origin().map(super::RaiseOrigin::Call),
            error_info,
        )
    }

    pub(super) fn exception_struct_raise_at(
        &mut self,
        reason: TypedExpr,
        span: &Span,
        origin: Option<super::RaiseOrigin>,
        error_info: bool,
    ) -> Result<Result<(Type, ExprKind), TypedExpr>, Diagnostic> {
        let Some(Shape::Struct { module, fields, .. }) = self.shapes.get(reason.ty).cloned() else {
            if self.may_be_exception(reason.ty) {
                return Err(self.reject(
                    "EXN-UNSUPPORTED",
                    "this erlang.error reason may be an exception struct whose module is not known statically",
                    span,
                ));
            }
            return Ok(Err(reason));
        };
        if !fields.iter().any(|(field, _)| field == "__exception__") {
            return Ok(Err(reason));
        }
        let name = module.strip_prefix("Elixir.").unwrap_or(&module).to_owned();
        // In an actor build the struct may become a process's exit reason.
        if self.target == Target::Actor && !self.shapes.is_sendable(reason.ty) {
            return Err(self.reject(
                "EXN-ACTOR-UNSUPPORTED",
                format!("raising {name} needs a struct layout that can cross the actor boundary"),
                span,
            ));
        }
        if module == "Elixir.KeyError" {
            self.record_capability(Capability::RAISE_KEY_ERROR, "raise KeyError");
            return Ok(Ok((
                Type::ATOM,
                ExprKind::RaiseKeyError {
                    exception: Box::new(reason),
                    origin,
                    error_info,
                },
            )));
        }
        if self
            .definitions
            .contains_key(&FunctionId::new(&name, "blame", 2))
        {
            return Err(self.reject(
                "EXN-UNSUPPORTED",
                format!("{name}.blame/2 changes the reported exception, which native programs cannot apply yet"),
                span,
            ));
        }
        let message = FunctionId::new(&name, "message", 1);
        if !self.definitions.contains_key(&message) {
            let formatter =
                builtin_message(&self.shapes, &name, &fields).map(RaisedMessage::Builtin);
            #[cfg(feature = "independent")]
            let formatter = formatter.or_else(|| {
                if name == "ExUnit.AssertionError" {
                    assertion::report(&self.shapes, &fields, &reason)
                } else {
                    None
                }
            });
            if let Some(message) = formatter {
                if matches!(
                    message,
                    RaisedMessage::Builtin(BuiltinMessage::UndefinedFunction(..))
                ) {
                    self.record_capability(Capability::UNDEFINED_FUNCTION_MESSAGE, &name);
                }
                self.record_capability(Capability::RAISE_EXCEPTION, &name);
                return Ok(Ok((
                    Type::ATOM,
                    ExprKind::RaiseException {
                        module: name,
                        message,
                        exception: Box::new(reason),
                        origin,
                        error_info,
                    },
                )));
            }
            return Err(self.reject(
                "EXN-CALL",
                format!("no native definition of {message} for the raised exception"),
                span,
            ));
        }
        // The placeholder stands for the raised value, which the runtime
        // passes when it reports the error.
        let placeholder = TypedExpr {
            id: format!("{}.raised", reason.id),
            span: reason.span.clone(),
            ty: reason.ty,
            kind: ExprKind::TryValue,
        };
        let (ty, kind) = self.lower_call(message.clone(), None, vec![placeholder], span)?;
        let ExprKind::Call(instance, _) = kind else {
            unreachable!("message/1 is a source definition");
        };
        // Actor builds evaluate a pure message callback while its actor is
        // available. Both success and failure are stored for later reporting.
        if self.target == Target::Actor
            && !self.lowered.get(&instance).is_some_and(|function| {
                self.pure_document(
                    &function.body,
                    &mut std::collections::BTreeSet::from([instance.clone()]),
                )
            })
        {
            return Err(self.reject(
                "EXN-ACTOR-UNSUPPORTED",
                format!(
                    "raising {name} in an actor build needs a {message} without observable effects"
                ),
                span,
            ));
        }
        self.record_capability(Capability::RAISE_EXCEPTION, &name);
        Ok(Ok((
            Type::ATOM,
            ExprKind::RaiseException {
                module: name,
                message: RaisedMessage::Callback(instance, ty),
                exception: Box::new(reason),
                origin,
                error_info,
            },
        )))
    }

    /// A map that may hold `__exception__: true` with an atom `__struct__`,
    /// which Elixir would report as that exception.
    pub(super) fn may_be_exception(&self, ty: Type) -> bool {
        self.shapes
            .alternatives(&ty)
            .iter()
            .any(|&member| match self.shapes.get(member) {
                Some(Shape::Map(entries, fields)) => {
                    let named = |field: &str| {
                        fields
                            .as_ref()
                            .is_some_and(|fields| fields.contains_key(field))
                    };
                    let dynamic_atoms = entries.as_ref().is_some_and(|(key, _)| {
                        self.shapes
                            .alternatives(key)
                            .iter()
                            .any(|member| member.is_atom())
                    });
                    dynamic_atoms || (named("__exception__") && named("__struct__"))
                }
                Some(Shape::Struct { fields, .. }) => {
                    fields.iter().any(|(field, _)| field == "__exception__")
                }
                _ => false,
            })
    }

    /// The layouts carried by explicit exception structs in the protected
    /// body. A mixed handler also needs the normalized native
    /// layout inferred from the same body.
    pub(super) fn raised_struct_binding(
        &mut self,
        effects: &Effects,
        class: &str,
        span: &Span,
    ) -> Result<Option<(Type, RescueMessage)>, Diagnostic> {
        let raised = effects.raised.get(class).cloned().unwrap_or_default();
        if class == UNICODE_CONVERSION_ERROR {
            return self.unicode_conversion_binding(effects, raised);
        }
        if raised.is_empty() {
            return Ok(None);
        }
        if class == "FunctionClauseError" {
            let native = self.function_clause_binding_shape(effects, span)?;
            let ty = self.shapes.union(raised.into_iter().chain([native]));
            return Ok(Some((
                ty,
                RescueMessage::FunctionClause {
                    native,
                    includes_raised: true,
                },
            )));
        }
        if class == "KeyError"
            && let Some((
                native,
                RescueMessage::KeyError {
                    key,
                    term,
                    update_keys,
                    missing_pairs,
                    ..
                },
            )) = self.key_error_binding(effects, span)?
        {
            // The binding takes either source: a raised struct is taken back
            // by its layout, a native KeyError builds the native layout.
            self.record_capability(MatchException::Key.binding_capability(), class);
            let ty = self.shapes.union(raised.into_iter().chain([native]));
            return Ok(Some((
                ty,
                RescueMessage::KeyError {
                    key,
                    term,
                    update_keys,
                    missing_pairs,
                    native,
                    includes_raised: true,
                },
            )));
        }
        // For ordinary native bindings, let the usual per-class analysis
        // determine the field types. A struct-only match has no native
        // term to infer, so it keeps just its original layouts.
        let native_term = if class == "BadBooleanError" {
            Some(
                effects
                    .errors
                    .iter()
                    .any(|error| matches!(error, RawErrorKind::BadBoolean(_))),
            )
        } else {
            MatchException::from_class(class).map(|kind| !effects.terms(kind).is_empty())
        };
        if let Some(present) = native_term {
            if present {
                return Ok(None);
            }
            return Ok(Some((
                self.shapes.union(raised),
                RescueMessage::ExceptionStruct,
            )));
        }
        if matches!(
            class,
            "CondClauseError"
                | "ErlangError"
                | "RuntimeError"
                | "ArgumentError"
                | "ArithmeticError"
                | "SystemLimitError"
                | "Regex.CompileError"
                | "Enum.EmptyError"
        ) {
            return Ok(None);
        }
        if class == "UndefinedFunctionError" && effects.undefined_call {
            return Ok(None);
        }
        if class == "Protocol.UndefinedError"
            && effects.errors.contains(&RawErrorKind::EnumerableAtom)
        {
            return Ok(None);
        }
        Ok(Some((
            self.shapes.union(raised.into_iter().collect::<Vec<_>>()),
            RescueMessage::ExceptionStruct,
        )))
    }

    pub(super) fn enumerable_error_shape(&mut self) -> Type {
        let protocol = self.shapes.atom("Elixir.Enumerable");
        self.exception_fields_shape(
            "Protocol.UndefinedError",
            [
                ("description", Type::Binary),
                ("protocol", protocol),
                ("value", Type::ATOM),
            ],
        )
    }

    fn unicode_conversion_binding(
        &mut self,
        effects: &Effects,
        raised: CanonicalTypes,
    ) -> Result<Option<(Type, RescueMessage)>, Diagnostic> {
        let native = effects.unicode();
        let includes_raised = !raised.is_empty();
        if native.is_empty() {
            return Ok(includes_raised
                .then(|| (self.shapes.union(raised), RescueMessage::ExceptionStruct)));
        }
        let binary = native
            .contains(&ChardataMode::Binary)
            .then(|| self.unicode_conversion_shape(ChardataMode::Binary));
        let charlist = native
            .contains(&ChardataMode::Charlist)
            .then(|| self.unicode_conversion_shape(ChardataMode::Charlist));
        let ty = self
            .shapes
            .union(raised.into_iter().chain(binary).chain(charlist));
        Ok(Some((
            ty,
            RescueMessage::UnicodeConversion {
                binary,
                charlist,
                includes_raised,
            },
        )))
    }

    pub(super) fn unicode_conversion_shape(&mut self, mode: ChardataMode) -> Type {
        let encoded = match mode {
            ChardataMode::Binary => Type::Binary,
            ChardataMode::Charlist => self.shapes.list(Some(Type::Integer)),
            ChardataMode::Io => unreachable!("IO reports an argument error"),
        };
        self.exception_fields_shape(
            UNICODE_CONVERSION_ERROR,
            [("encoded", encoded), ("message", Type::Binary)],
        )
    }

    pub(super) fn rescue_arity(&mut self, effects: &Effects, reason: &str) -> Type {
        if effects
            .traced_atoms
            .iter()
            .any(|ty| self.shapes.can_be_atom(ty, reason))
        {
            let nil = self.shapes.atom("nil");
            self.shapes.union([Type::Integer, nil])
        } else {
            Type::Integer
        }
    }

    pub(super) fn function_clause_binding_shape(
        &mut self,
        effects: &Effects,
        span: &Span,
    ) -> Result<Type, Diagnostic> {
        if effects.unknown_clause {
            return Err(self.reject(
                "EXN-TYPE",
                "rescue bindings require a known function clause identity",
                span,
            ));
        }
        let arity = self.rescue_arity(effects, "function_clause");
        Ok(self.exception_fields_shape(
            "FunctionClauseError",
            [
                ("module", Type::ATOM),
                ("function", Type::ATOM),
                ("arity", arity),
                ("kind", Type::ATOM),
                ("args", Type::ATOM),
                ("clauses", Type::ATOM),
            ],
        ))
    }
}
