//! Exception facts for calls that cross a recursive handler. Collect
//! completed callees directly. A back edge uses the preceding pass for
//! exactly this specialization, then we check it against the completed
//! graph before accepting the program.
use super::ets::{EtsCall, EtsOperation};
use super::{
    Analyzer, BinaryOp, CanonicalTypes, CatchReason, ChardataMode, Diagnostic, ExprKind,
    FunctionId, InstanceKey, LibraryException, ListFallback, ListOperation, LoweredFunction,
    MatchException, Projection, RaiseKind, RawErrorKind, Shapes, Span, TransferKind, Type, TypeKey,
    TypedExpr, bad_boolean_term, erlang_error_term, exception, match_exception_term,
    match_exception_terms,
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default, Clone, PartialEq, Eq)]
pub(super) struct Effects {
    pub classes: BTreeSet<Result<String, ()>>,
    pub errors: BTreeSet<RawErrorKind<TypeKey>>,
    pub raised: BTreeMap<String, CanonicalTypes>,
    pub raw_atoms: CanonicalTypes,
    pub raw_classes: BTreeSet<&'static str>,
    pub undefined_call: bool,
    pub unknown_clause: bool,
    pub traced_atoms: CanonicalTypes,
    transfers: BTreeMap<TransferKind, CanonicalTypes>,
    site: Option<HandlerSite>,
    handled_error: bool,
}

impl Effects {
    // An exhaustive inner catch hides its protected errors. Retain
    // the outer catch if any unprotected operation can still raise or
    // the recursive call graph is incomplete.
    pub(super) fn errors_handled(&self) -> bool {
        self.handled_error
            && self.site.is_none()
            && self.classes.is_empty()
            && self.errors.is_empty()
            && self.raw_atoms.is_empty()
            && self.raw_classes.is_empty()
            && !self.undefined_call
            && !self.unknown_clause
            && self.raised.is_empty()
    }

    fn record(&mut self, kind: &ExprKind, handled: Handled) {
        if let ExprKind::Transfer(tag, reason, _) = kind
            && !handled.covers(*tag)
        {
            self.transfers.entry(*tag).or_default().insert(reason.ty);
        }
        if handled.error {
            self.handled_error = true;
            return;
        }
        self.classes.extend(rescue_class(kind));
        self.errors.extend(raw_errors(kind));
        match kind {
            ExprKind::ErlangAtomRaise { reason, origin } => {
                if !matches!(origin, super::RaiseOrigin::Call(_)) {
                    self.traced_atoms.insert(reason.ty);
                }
                self.raw_atoms.insert(reason.ty);
            }
            ExprKind::IntegerBinary(op, ..) if op.needs_nonzero_rhs() => {
                self.raw_classes.insert("ArithmeticError");
            }
            ExprKind::FloatBinary(..)
            | ExprKind::Case {
                exhaustive: false,
                failure: super::pattern::MatchFailure::Arithmetic(_),
                ..
            } => {
                self.raw_classes.insert("ArithmeticError");
            }
            ExprKind::Case {
                exhaustive: false,
                failure: super::pattern::MatchFailure::Function(..),
                ..
            } => {
                self.raw_classes.insert("FunctionClauseError");
            }
            ExprKind::UndefinedMfa { .. } | ExprKind::UndefinedExternalCall { .. } => {
                self.raw_classes.insert("UndefinedFunctionError");
            }
            ExprKind::ActorLink {
                message: Some(_), ..
            } => {
                self.raw_classes.insert("ErlangError");
            }
            ExprKind::Cond(_) => {
                self.raw_classes.insert("CondClauseError");
            }
            ExprKind::ListAccess(..)
            | ExprKind::ListLength { .. }
            | ExprKind::BifArgumentError { .. }
            | ExprKind::DynamicTupleElement { .. }
            | ExprKind::DecodePacket(_)
            | ExprKind::Ets(EtsCall {
                operation: EtsOperation::Lookup | EtsOperation::Member | EtsOperation::Exists,
                ..
            }) => {
                self.raw_classes.insert("ArgumentError");
            }
            ExprKind::ErlangRaise { reason, .. } if reason.bad_argument_payload().is_some() => {
                self.raw_classes.insert("ArgumentError");
            }
            ExprKind::ErlangRaise { reason, .. } if matches!(&reason.kind, ExprKind::Atom(name) if name == "badarith") =>
            {
                self.raw_classes.insert("ArithmeticError");
            }
            _ => {}
        }
        match kind {
            ExprKind::UndefinedMfa { .. } | ExprKind::UndefinedExternalCall { .. } => {
                self.undefined_call = true
            }
            ExprKind::ErlangAtomRaise { reason, .. } if !matches!(&reason.kind, ExprKind::Atom(name) if name != "undef") =>
            {
                self.undefined_call = true;
            }
            ExprKind::Case {
                failure: super::pattern::MatchFailure::Function(_, _, None),
                exhaustive: false,
                ..
            } => self.unknown_clause = true,

            ExprKind::RaiseKeyError { exception, .. } => {
                self.raised
                    .entry("KeyError".to_owned())
                    .or_default()
                    .insert(exception.ty);
            }
            ExprKind::RaiseException {
                module, exception, ..
            } => {
                self.raised
                    .entry(module.clone())
                    .or_default()
                    .insert(exception.ty);
            }
            _ => {}
        }
    }

    fn include(&mut self, other: &Self, handled: Handled) {
        for (tag, types) in &other.transfers {
            if !handled.covers(*tag) {
                self.transfers.entry(*tag).or_default().extend(types.iter());
            }
        }
        self.handled_error |= handled.error || other.handled_error;
        if handled.error {
            return;
        }
        self.raw_atoms.extend(other.raw_atoms.iter());
        self.raw_classes.extend(other.raw_classes.iter().copied());
        self.undefined_call |= other.undefined_call;
        self.unknown_clause |= other.unknown_clause;
        self.traced_atoms.extend(other.traced_atoms.iter());
        self.classes.extend(other.classes.iter().cloned());
        self.errors.extend(other.errors.iter().copied());
        for (module, types) in &other.raised {
            self.raised
                .entry(module.clone())
                .or_default()
                .extend(types.iter());
        }
    }

    pub(super) fn terms(&self, class: MatchException) -> CanonicalTypes {
        self.errors
            .iter()
            .filter_map(|kind| match kind {
                RawErrorKind::Match(source, ty) if *source == class => Some(ty.ty()),
                _ => None,
            })
            .collect()
    }

    pub(super) fn unicode(&self) -> BTreeSet<ChardataMode> {
        self.errors
            .iter()
            .filter_map(|kind| match kind {
                RawErrorKind::UnicodeConversion(mode) => Some(*mode),
                _ => None,
            })
            .collect()
    }
}

type Specialization = (FunctionId, InstanceKey);
type HandlerSite = (Specialization, String);

// A handler can wrap a caught value inside a fresh tuple. Keep a stable
// name for the joined input when it contains the previous union. Keep
// the original variants so the backend can unpack each runtime error.
#[derive(Default)]
struct HandlerInput {
    observed: Option<TypeKey>,
    previous: Option<TypeKey>,
    slot: Option<Type>,
}

impl HandlerInput {
    fn refine(&mut self, shapes: &mut Shapes) -> bool {
        let Some(current) = self.observed.take() else {
            return false;
        };
        let Some(previous) = self.previous.replace(current) else {
            return false;
        };
        if previous == current {
            return false;
        }
        let body = current.ty();
        if shapes.alternatives(&body).len() < 2 {
            return self.slot.take().is_some();
        }
        if self.slot.is_none()
            && (shapes.alternatives(&previous.ty()).len() < 2
                || !shapes
                    .alternatives(&body)
                    .iter()
                    .any(|&member| shapes.layout_contains(member, previous.ty())))
        {
            return false;
        }
        self.slot = Some(shapes.bind_recursive_union(self.slot, body));
        true
    }
}

impl Analyzer<'_> {
    // Each back edge and handler belongs to a concrete call layout.
    // A generated instance number alone may change between passes.
    fn catch_specialization(&self, id: &FunctionId) -> Option<Specialization> {
        let frame = self.stack.iter().find(|frame| frame.instance == *id)?;
        let (args, _) = self
            .instances
            .get(&frame.source)?
            .iter()
            .find(|(_, instance)| **instance == *id)?;
        Some((frame.source.clone(), args.clone()))
    }

    pub(super) fn catch_input(
        &mut self,
        effects: &Effects,
        transfer: Option<TransferKind>,
        reason: Type,
    ) -> Type {
        let Some(site) = &effects.site else {
            return reason;
        };
        let input = self
            .catches
            .inputs
            .entry((site.clone(), transfer))
            .or_default();
        input.observed = Some(reason.canonical_key());
        input.slot.unwrap_or(reason)
    }
}

#[derive(Default)]
pub(super) struct Recursion {
    // A handler can be the only way a recursive function returns.
    // Defer the success arm in that case, then require a complete pass
    // using the handler's actual return layout before emitting any code.
    pub protected: Option<(usize, String)>,
    pub direct: Option<usize>,
    pub provisional: BTreeMap<FunctionId, Span>,
    inputs: BTreeMap<(HandlerSite, Option<TransferKind>), HandlerInput>,
    prior: BTreeMap<Specialization, Effects>,
    required: BTreeMap<FunctionId, Specialization>,
}

// The same function may run both inside and outside a nested handler.
// Carry that distinction along call edges, including recursive edges.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Handled {
    throw: bool,
    exit: bool,
    error: bool,
}

impl Handled {
    pub(super) fn covers(self, tag: TransferKind) -> bool {
        match tag {
            TransferKind::Throw => self.throw,
            TransferKind::Exit => self.exit,
        }
    }

    pub(super) fn protected(mut self, caught: &[(CatchReason, Box<TypedExpr>)]) -> Self {
        for (reason, handler) in caught {
            // A missing match rethrows. Guards and partial patterns
            // must continue to contribute to the enclosing handler.
            if !matches!(
                &handler.kind,
                ExprKind::Case {
                    exhaustive: true,
                    ..
                }
            ) {
                continue;
            }
            match reason {
                CatchReason::Transfer(TransferKind::Throw) => self.throw = true,
                CatchReason::Transfer(TransferKind::Exit) => self.exit = true,
                // Only forwarding the caught reason exposes the original
                // payload layout. A replacement contributes its own type.
                CatchReason::Error(layout) => self.error |= !layout.forwards,
            }
        }
        self
    }
}

fn collect<'a>(
    body: &'a TypedExpr,
    functions: &'a BTreeMap<FunctionId, LoweredFunction>,
) -> (Effects, BTreeMap<(FunctionId, Handled), Span>) {
    let mut effects = Effects::default();
    let mut pending = vec![(body, Handled::default())];
    let mut visited = BTreeSet::new();
    let mut missing = BTreeMap::new();
    while let Some((expr, handled)) = pending.pop() {
        effects.record(&expr.kind, handled);
        match &expr.kind {
            ExprKind::Call(id, _) | ExprKind::TailCall { target: id, .. }
                if visited.insert((id.clone(), handled)) =>
            {
                if let Some(function) = functions.get(id) {
                    pending.push((&function.body, handled));
                } else {
                    missing.insert((id.clone(), handled), expr.span.clone());
                }
            }
            ExprKind::TryHandle {
                body,
                success,
                rescues,
                caught,
            } => {
                pending.push((body, handled.protected(caught)));
                // Handlers and else clauses can themselves transfer.
                pending.extend(success.iter().map(|arm| (arm.as_ref(), handled)));
                pending.extend(rescues.iter().map(|arm| (&arm.body, handled)));
                pending.extend(caught.iter().map(|(_, arm)| (arm.as_ref(), handled)));
                continue;
            }
            _ => {}
        }
        pending.extend(expr.children().map(|child| (child, handled)));
    }
    (effects, missing)
}

impl Analyzer<'_> {
    pub(super) fn catch_effects(&mut self, body: &TypedExpr) -> Result<Effects, Diagnostic> {
        let (mut effects, missing) = collect(body, &self.lowered);
        let recursive = !missing.is_empty();
        for ((id, handled), span) in missing {
            let key = self.catch_specialization(&id).ok_or_else(|| {
                self.reject(
                    "EXN-TYPE-UNRESOLVED",
                    "missing callee during exception analysis",
                    &span,
                )
            })?;
            if let Some(previous) = self.catches.prior.get(&key) {
                effects.include(previous, handled);
            }
            self.catches.required.insert(id, key);
        }
        if recursive {
            let caller = self
                .stack
                .last()
                .and_then(|frame| self.catch_specialization(&frame.instance))
                .ok_or_else(|| {
                    self.reject(
                        "EXN-TYPE-UNRESOLVED",
                        "missing recursive handler identity",
                        &body.span,
                    )
                })?;
            effects.site = Some((caller, body.id.clone()));
        }
        Ok(effects)
    }

    pub(super) fn refine_catches(&mut self) -> Result<bool, Diagnostic> {
        let mut next = BTreeMap::new();
        let mut rebound = false;
        for input in self.catches.inputs.values_mut() {
            rebound |= input.refine(&mut self.shapes);
        }
        for (id, key) in std::mem::take(&mut self.catches.required) {
            let Some(function) = self.lowered.get(&id) else {
                return Err(Diagnostic::error(
                    "EXN-TYPE-UNRESOLVED",
                    format!("missing recursive catch target {id}"),
                ));
            };
            let (effects, missing) = collect(&function.body, &self.lowered);
            if let Some(span) = missing.values().next() {
                return Err(self.reject(
                    "EXN-TYPE-UNRESOLVED",
                    "incomplete recursive exception analysis",
                    span,
                ));
            }
            next.insert(key, effects);
        }
        let changed = rebound || self.catches.prior != next;
        self.catches.prior = next;
        Ok(changed)
    }

    pub(super) fn caught_transfer(&mut self, effects: &Effects, tag: TransferKind) -> Option<Type> {
        let reasons = effects.transfers.get(&tag)?;
        let reason = if reasons.iter().count() == 1 {
            reasons.iter().next()?
        } else {
            self.shapes.union(reasons.iter())
        };
        Some(self.catch_input(effects, Some(tag), reason))
    }

    pub(super) fn caught_union(&mut self, reasons: CanonicalTypes) -> Option<Type> {
        (!reasons.is_empty()).then(|| self.shapes.union(reasons))
    }
}

fn rescue_class(kind: &ExprKind) -> Option<Result<String, ()>> {
    match kind {
        ExprKind::RaiseKeyError { .. } => Some(Ok("KeyError".to_owned())),
        ExprKind::RaiseException { module, .. } => Some(Ok(module.clone())),
        ExprKind::Raise(RaiseKind::Runtime | RaiseKind::ExplicitRuntime, ..) => {
            Some(Ok("RuntimeError".to_owned()))
        }
        ExprKind::Raise(RaiseKind::Argument, ..)
        | ExprKind::DecodePacket(_)
        | ExprKind::Ets(EtsCall {
            operation: EtsOperation::Lookup | EtsOperation::Member | EtsOperation::Exists,
            ..
        }) => Some(Ok("ArgumentError".to_owned())),
        ExprKind::ErlangRaise { reason, .. } if reason.bad_argument_payload().is_some() => {
            Some(Ok("ArgumentError".to_owned()))
        }
        ExprKind::EmptyEnumeration(_) => Some(Ok("Enum.EmptyError".to_owned())),
        ExprKind::IntegerBinary(BinaryOp::Divide | BinaryOp::Remainder, left, right)
            if left.ty.is_integer() && right.ty.is_integer() =>
        {
            // Numeric analysis promotes a quotient that is unproven or out of i64 range.
            Some(Ok("ArithmeticError".to_owned()))
        }
        ExprKind::Case {
            exhaustive: false, ..
        } => Some(match match_exception_term(kind) {
            Some((exception @ (MatchException::Case | MatchException::Assignment), _)) => {
                Ok(exception.class().to_owned())
            }
            _ => Err(()),
        }),
        ExprKind::TryHandle { .. }
        | ExprKind::TryValue
        | ExprKind::TryReason
        | ExprKind::Call(..)
        | ExprKind::TailCall { .. }
        | ExprKind::Case {
            exhaustive: true, ..
        }
        | ExprKind::Project {
            projection: Projection::StructField(_),
            ..
        }
        | ExprKind::Atom(_)
        | ExprKind::Integer(_)
        | ExprKind::LargeInteger(_)
        | ExprKind::Float(_)
        | ExprKind::Binary(_)
        | ExprKind::Variable(_)
        | ExprKind::CaseValue { .. }
        | ExprKind::Compare(..)
        | ExprKind::Block(_)
        | ExprKind::Tuple(_)
        | ExprKind::Struct(_)
        | ExprKind::List { .. }
        | ExprKind::FunctionRef
        | ExprKind::Transfer(..) => None,
        _ => Some(Err(())),
    }
}

/// Whether native code raises an ArgumentError for this library function.
pub(super) fn raises_argument_error(kind: &ExprKind) -> bool {
    matches!(
        kind,
        ExprKind::TrimPattern(..)
            | ExprKind::IntegerPrefix { radix: Some(_), .. }
            | ExprKind::RangeNew { step: Some(_), .. }
            | ExprKind::ListEndpoint {
                empty: ListFallback::Raise,
                ..
            }
            | ExprKind::ValidateStructResult(_)
    )
}

/// The other exception that native code raises for a library function.
pub(super) fn library_exception(kind: &ExprKind) -> Option<LibraryException> {
    match kind {
        ExprKind::EmptyEnumeration(_)
        | ExprKind::ListSequence {
            operation: ListOperation::Min | ListOperation::Max,
            ..
        } => Some(LibraryException::EmptyEnumeration),
        ExprKind::RegexCompile { result: None, .. } => Some(LibraryException::RegexCompile),
        ExprKind::Regex { .. } | ExprKind::RegexReplace { .. } | ExprKind::RegexSplit { .. } => {
            Some(LibraryException::RegexLimit)
        }
        _ => None,
    }
}

fn raw_errors(kind: &ExprKind) -> impl Iterator<Item = RawErrorKind<TypeKey>> + use<> {
    let special = match kind {
        ExprKind::Raise(kind, _, _) => Some(RawErrorKind::Raised(*kind)),
        ExprKind::ResourceConsume {
            mode: super::ResourceMode::Resource,
            ..
        } => Some(RawErrorKind::EnumerableAtom),
        ExprKind::RaiseException { exception, .. } | ExprKind::RaiseKeyError { exception, .. } => {
            Some(RawErrorKind::RaisedStruct(exception.ty))
        }
        _ if raises_argument_error(kind) => Some(RawErrorKind::Raised(RaiseKind::Argument)),
        _ if let Some(exception) = library_exception(kind) => {
            Some(RawErrorKind::Library(exception))
        }
        _ => exception::unicode_conversion_mode(kind)
            .map(RawErrorKind::UnicodeConversion)
            .or_else(|| bad_boolean_term(kind).map(RawErrorKind::BadBoolean))
            .or_else(|| erlang_error_term(kind).map(RawErrorKind::Term)),
    };
    let invalid_path =
        matches!(kind, ExprKind::Filename(operation, args) if operation.converts_path_terms(args))
            .then_some(RawErrorKind::Raised(RaiseKind::Argument));
    special
        .into_iter()
        .chain(invalid_path)
        .chain(
            match_exception_terms(kind).map(|(exception, ty)| RawErrorKind::Match(exception, ty)),
        )
        .map(|source| source.map(Type::canonical_key))
}
