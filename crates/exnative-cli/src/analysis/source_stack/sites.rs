//! Collect reachable failures before choosing the common stack layouts.
//! A startup result only carries failures from that initializer. The source
//! stack and the actor monitor still use the program's shared representation.
use super::*;
use crate::analysis::{BitPart, CanonicalTypes, LibraryException, Repr, SendFileSource, TypedExpr};

pub(super) struct Sites {
    pub(super) raised: BTreeSet<RaiseKind>,
    pub(super) library: BTreeSet<LibraryException>,
    pub(super) thrown: BTreeMap<Repr, Type>,
    pub(super) erlang: BTreeMap<Repr, Type>,
    pub(super) exceptions: BTreeMap<Repr, Type>,
    pub(super) matched: BTreeMap<(MatchException, Repr), Type>,
    pub(super) bad_boolean: BTreeMap<Repr, Type>,
    pub(super) builtin_arguments: BTreeMap<Repr, Type>,
    pub(super) source_arguments: BTreeMap<Repr, Type>,
    pub(super) function_arguments: BTreeMap<Repr, Type>,
    pub(super) has_callback_exit: bool,
    pub(super) has_arithmetic: bool,
    pub(super) has_raised_arithmetic: bool,
    pub(super) has_badarg: bool,
    pub(super) has_erlang_atom: bool,
    pub(super) has_cond_clause: bool,
    pub(super) has_timeout_value: bool,
}

impl Sites {
    pub(super) fn reasons(
        self,
        all: &ActorFailures,
        shapes: &mut crate::shapes::Shapes,
    ) -> CanonicalTypes {
        let mut types = CanonicalTypes::default();
        types.extend(self.raised.iter().map(|kind| all.raised[kind].reason));
        types.extend(self.library.iter().map(|kind| all.library[kind].reason));
        types.extend(self.exceptions.keys().map(|key| all.exceptions[key].reason));
        types.extend(self.erlang.keys().map(|key| all.erlang[key].reason));
        types.extend(self.matched.keys().map(|key| all.matched[key].1.reason));
        types.extend(
            self.bad_boolean
                .keys()
                .map(|key| all.bad_boolean[key].1.reason),
        );
        // These all carry an atom and the shared source stack.
        if self.has_arithmetic
            || self.has_raised_arithmetic
            || self.has_badarg
            || self.has_erlang_atom
            || self.has_cond_clause
            || self.has_timeout_value
            || !self.function_arguments.is_empty()
        {
            types.insert(shapes.tuple(vec![Type::ATOM, all.stack]));
        }
        types
    }
}
impl Analyzer<'_> {
    pub(super) fn failure_sites<'a>(&'a self, mut pending: Vec<(&'a TypedExpr, bool)>) -> Sites {
        let mut checked = BTreeSet::new();
        let mut raised = BTreeSet::new();
        let mut library = BTreeSet::new();
        let mut thrown = BTreeMap::new();
        let mut erlang = BTreeMap::new();
        let mut exceptions = BTreeMap::new();
        let mut matched = BTreeMap::new();
        let mut bad_boolean = BTreeMap::new();
        let mut builtin_arguments = BTreeMap::new();
        let mut source_arguments = BTreeMap::new();
        let mut has_callback_exit = false;
        let mut has_arithmetic = false;
        let mut has_raised_arithmetic = false;
        let mut has_badarg = false;
        let mut has_erlang_atom = false;
        let mut has_cond_clause = false;
        let mut has_timeout_value = false;
        let mut function_arguments = BTreeMap::new();
        // Retain one term per runtime layout. The generated stack and error
        // dispatchers select variants by storage, never by atom facts.
        let retained = |ty| (self.shapes.repr(ty), ty);
        let failure = |(kind, ty)| ((kind, self.shapes.repr(ty)), ty);
        while let Some((body, uncaught_throw)) = pending.pop() {
            body.walk(&mut |expr| match &expr.kind {
                ExprKind::Call(target, _) | ExprKind::TailCall { target, .. } if checked.insert((target.clone(), uncaught_throw)) => {
                    if let Some(function) = self.lowered.get(target) {
                        pending.push((&function.body, uncaught_throw));
                    }
                }
                ExprKind::Raise(kind, _, Some(_)) => {
                    raised.insert(*kind);
                }
                ExprKind::BitBuild(parts) if parts.iter().any(BitPart::may_fail) => {
                    has_badarg = true;
                }
                kind if catch::raises_argument_error(kind) => {
                    raised.insert(RaiseKind::Argument);
                }
                kind if let Some(exception) = catch::library_exception(kind) => {
                    library.insert(exception);
                }
                ExprKind::HasFunctionArity(..)
                | ExprKind::StrictFloat(..)
                | ExprKind::BifArgumentError {
                    origin: Some(_), ..
                }
                | ExprKind::ClockTime {
                    unit: Some(UnitSource::Operand(_)),
                    origin: Some(_),
                    ..
                } => {
                    has_badarg = true;
                }
                ExprKind::FileHandle(call)
                    if self.target == Target::Actor && call.operation.can_report_wrong_owner() =>
                {
                    has_erlang_atom = true;
                }
                ExprKind::ErlangRaise { reason, origin: Some(_) }
                    if !matches!(&reason.kind, ExprKind::Atom(name) if name == "badarith")
                        && reason.bad_argument_payload().is_none()
                        && crate::analysis::can_retain_exception_term(&self.shapes, self.target, reason.ty) =>
                {
                    // Distinct literal atoms share one runtime representation.
                    let ty = if reason.ty.is_atom() { Type::ATOM } else { reason.ty };
                    erlang.extend([retained(ty)]);
                }
                ExprKind::SendFile(call) if call.source == SendFileSource::Handle => {
                    has_erlang_atom = true;
                }
                ExprKind::ErlangAtomRaise { .. } => {
                    has_erlang_atom = true;
                }
                ExprKind::ConvertTimeUnit {
                    operands,
                    from,
                    to,
                    origin: Some(_),
                    ..
                } if !operands[0].ty.is_integer()
                    || matches!(from, UnitSource::Operand(_))
                    || matches!(to, UnitSource::Operand(_)) =>
                {
                    has_badarg = true;
                }
                ExprKind::RaiseKeyError {
                    exception,
                    origin: Some(_),
                    ..
                }
                | ExprKind::RaiseException {
                    exception,
                    origin: Some(_),
                    ..
                } => {
                    exceptions.extend([retained(exception.ty)]);
                }
                // Callback exit reasons stay raw in the monitor, but the
                // server report needs the origin even without a catch stack.
                ExprKind::Transfer(TransferKind::Exit, _, Some(_)) if !uncaught_throw => {
                    has_callback_exit = true;
                }
                ExprKind::Transfer(TransferKind::Throw, value, Some(_))
                    if uncaught_throw && self.shapes.is_sendable(value.ty) =>
                {
                    thrown.extend(self.shapes.alternatives(&value.ty).iter().copied().map(retained));
                }
                ExprKind::BadBoolean {
                    value,
                    origin: Some(_),
                    ..
                } if self.shapes.is_sendable(value.ty) => {
                    bad_boolean.extend([retained(value.ty)]);
                }
                ExprKind::Case {
                    failure: MatchFailure::Function(_, Some(arguments), _),
                    exhaustive: false,
                    ..
                } => {
                    function_arguments.extend([retained(*arguments)]);
                }
                ExprKind::MapHasKey {
                    bad_map: Some(term),
                    actor_arguments: Some(arguments),
                    ..
                }
                | ExprKind::MapSize {
                    bad_map: Some(term),
                    actor_arguments: Some(arguments),
                    ..
                } => {
                    builtin_arguments.extend([retained(*arguments)]);
                    matched.extend([failure((MatchException::BadMap, *term))]);
                }
                ExprKind::MapGetRequired {
                    actor_arguments,
                    ..
                } => {
                    builtin_arguments.extend(actor_arguments.iter().copied().map(retained));
                    matched.extend(
                        match_exception_terms(&expr.kind)
                            .filter(|(_, ty)| self.shapes.is_sendable(*ty)).map(failure),
                    );
                }
                ExprKind::MapReplace(replacement) => {
                    builtin_arguments.extend(replacement.actor_arguments.map(retained));
                    matched.extend(
                        match_exception_terms(&expr.kind)
                            .filter(|(_, ty)| self.shapes.is_sendable(*ty)).map(failure),
                    );
                }
                ExprKind::ListLength {
                    actor_arguments: Some(arguments),
                    ..
                }
                | ExprKind::TupleSize {
                    actor_arguments: Some(arguments),
                    ..
                }
                | ExprKind::Project {
                    projection: Projection::ActorTupleElement { arguments, .. },
                    ..
                }
                | ExprKind::DynamicTupleElement {
                    actor_arguments: Some(arguments),
                    ..
                }
                | ExprKind::BitSize {
                    actor_arguments: Some(arguments),
                    ..
                }
                | ExprKind::BinaryPart {
                    actor_arguments: Some(arguments),
                    ..
                }
                | ExprKind::AtomToBinary {
                    actor_arguments: Some(arguments),
                    ..
                } => {
                    builtin_arguments.extend([retained(*arguments)]);
                    has_badarg = true;
                }
                kind if let Some(call) = kind.builtin_call() => {
                    if let Some(arguments) = call.argument_list(&self.argument_lists, &self.shapes) {
                        builtin_arguments.extend([retained(arguments)]);
                        has_badarg = true;
                    }
                }
                ExprKind::DecodePacket(call) => {
                    if let Some(arguments) = call.actor_arguments {
                        builtin_arguments.extend([retained(arguments)]);
                        has_badarg = true;
                    }
                }
                ExprKind::BadMap { value, arguments }
                    if self.shapes.is_sendable(value.ty) && self.shapes.is_sendable(arguments.ty) =>
                {
                    source_arguments.extend([retained(arguments.ty)]);
                    matched.extend([failure((MatchException::BadMap, value.ty))]);
                }
                kind => {
                    has_arithmetic |= actor_division_name(kind).is_some();
                    has_raised_arithmetic |= matches!(kind, ExprKind::ErlangRaise { reason, origin: Some(_) }
                        if matches!(&reason.kind, ExprKind::Atom(name) if name == "badarith"))
                        || matches!(kind, ExprKind::Case { exhaustive: false, failure: MatchFailure::Arithmetic(_), .. });
                    has_cond_clause |= cond_failure_span(kind, &self.shapes).is_some();
                    has_timeout_value |= expr.actor_timeout_failure_span().is_some();
                    for (exception, ty) in match_exception_terms(kind) {
                        if (matches!(exception, MatchException::Key | MatchException::MapKey | MatchException::BadFunction | MatchException::BadArity)
                            || matches!(kind, ExprKind::MapField { .. })
                            || matches!(kind, ExprKind::ErlangMatchRaise { .. })
                            || matches!(kind, ExprKind::Case { failure, .. } if failure.actor_exception().is_some()))
                            && self.shapes.is_sendable(ty)
                        {
                            matched.extend([failure((exception, ty))]);
                        }
                    }
                }
            });
        }
        Sites {
            raised,
            library,
            thrown,
            erlang,
            exceptions,
            matched,
            bad_boolean,
            builtin_arguments,
            source_arguments,
            function_arguments,
            has_callback_exit,
            has_arithmetic,
            has_raised_arithmetic,
            has_badarg,
            has_erlang_atom,
            has_cond_clause,
            has_timeout_value,
        }
    }
}
