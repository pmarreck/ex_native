use crate::analysis::Capability;
use crate::analysis::{
    Adapter, ExprKind, FunctionId, ListOperation, MatchStep, Program, RadixOp, TypedExpr,
};
use crate::int_checked::CheckedError;
use crate::int_digits::{ParseSmallError, digit_prefix, integer_radix, parse_small};
use std::borrow::Cow;
use std::collections::BTreeMap;

// Tail cycles are separated from ordinary calls. Memoize exact i64 facts by
// call context. A work bound makes conservative promotion the fallback for
// unusually large acyclic call expansions.
const MAX_VISITS: usize = 32_768;

pub fn bigint_reason(program: &Program) -> Option<Vec<String>> {
    if let Some(path) = program
        .reachability
        .capabilities
        .get(&Capability::C_FFI_UNSIGNED)
    {
        return Some(
            path.iter()
                .cloned()
                .chain(["uint64_t result may exceed i64".into(), "bigint".into()])
                .collect(),
        );
    }
    if let Some(path) = program
        .reachability
        .adapters
        .get("ExNative.ETF.serve_integer/1")
        .or_else(|| {
            program
                .reachability
                .capabilities
                .get(&Capability::ETF_WIDE_INTEGER)
        })
    {
        return Some(
            path.iter()
                .cloned()
                .chain(["ETF input may exceed i64".into(), "bigint".into()])
                .collect(),
        );
    }
    if let Some(path) = program
        .reachability
        .capabilities
        .get(&Capability::BIT_POPULATION_COUNT)
    {
        return Some(
            path.iter()
                .cloned()
                .chain([
                    "variable-length bit population count may exceed i64".into(),
                    "bigint".into(),
                ])
                .collect(),
        );
    }
    if let Some(path) = program
        .reachability
        .capabilities
        .get(&Capability::FLOAT_ROUND)
    {
        return Some(
            path.iter()
                .cloned()
                .chain(["rounded float may exceed i64".into(), "bigint".into()])
                .collect(),
        );
    }
    if program
        .reachability
        .capabilities
        .contains_key(&Capability::INTEGER_ARITHMETIC)
        && let Some(path) = [
            Capability::TAIL_LOOP,
            Capability::TAIL_BECOME,
            Capability::TAIL_DISPATCHER,
            Capability::NON_TAIL_RECURSION,
        ]
        .iter()
        .find_map(|capability| program.reachability.capabilities.get(capability))
    {
        return Some(
            path.iter()
                .cloned()
                .chain([
                    "arithmetic across a recursive cycle".into(),
                    "bigint".into(),
                ])
                .collect(),
        );
    }
    if !program
        .reachability
        .capabilities
        .contains_key(&Capability::INTEGER_ARITHMETIC)
        && !program
            .reachability
            .capabilities
            .contains_key(&Capability::INTEGER_PARSING)
        && !program
            .functions
            .values()
            .any(|function| has_wide_value(&function.body))
    {
        return None;
    }
    let mut proof = Proof {
        program,
        visits: MAX_VISITS,
        stack: Vec::new(),
        results: BTreeMap::new(),
    };
    proof.call(&program.entry, Vec::new()).err()
}

fn wide_bit_field(kind: &ExprKind) -> bool {
    matches!(kind, ExprKind::CaseValue { steps, .. } if steps.iter().any(|step| matches!(step, MatchStep::Bits { wide: true, .. })))
}

fn has_wide_value(expr: &TypedExpr) -> bool {
    matches!(&expr.kind, ExprKind::LargeInteger(_))
        || wide_bit_field(&expr.kind)
        || expr.children().any(has_wide_value)
}

// Only integers need a value fact here. None denotes a non-integer.
type Fact = Option<i64>;
type Reason = Vec<String>;

struct Proof<'a> {
    program: &'a Program,
    visits: usize,
    stack: Vec<String>,
    results: BTreeMap<(FunctionId, Vec<Fact>), Fact>,
}

impl Proof<'_> {
    fn reason(&self, detail: &str) -> Reason {
        self.stack
            .iter()
            .cloned()
            .chain([detail.to_owned(), "bigint".to_owned()])
            .collect()
    }

    fn call(&mut self, id: &FunctionId, arguments: Vec<Fact>) -> Result<Fact, Reason> {
        if self.stack.len() == 128 {
            return Err(self.reason("integer range analysis call-depth limit"));
        }
        let key = (id.clone(), arguments);
        if let Some(fact) = self.results.get(&key) {
            return Ok(*fact);
        }
        let function = &self.program.functions[id];
        let bindings = function
            .params
            .iter()
            .map(|(version, _)| *version)
            .zip(key.1.iter().copied())
            .collect();
        self.stack.push(id.to_string());
        let fact = self.expression(&function.body, &bindings)?;
        self.stack.pop();
        self.results.insert(key, fact);
        Ok(fact)
    }

    fn integer(&mut self, expr: &TypedExpr, bindings: &BTreeMap<u32, Fact>) -> Result<i64, Reason> {
        self.expression(expr, bindings)?
            .ok_or_else(|| self.reason("integer range unavailable"))
    }

    fn expression(
        &mut self,
        expr: &TypedExpr,
        bindings: &BTreeMap<u32, Fact>,
    ) -> Result<Fact, Reason> {
        if self.visits == 0 {
            return Err(self.reason("integer range analysis work limit"));
        }
        self.visits -= 1;
        match &expr.kind {
            ExprKind::Integer(value) => Ok(Some(*value)),
            ExprKind::DynamicTupleElement {
                tuple,
                index,
                actor_arguments,
            } => {
                self.expression(tuple, bindings)?;
                if actor_arguments.is_some() {
                    let index = self.integer(index, bindings)?;
                    index
                        .checked_add(1)
                        .ok_or_else(|| self.reason("one-based tuple index may exceed i64"))?;
                } else {
                    self.expression(index, bindings)?;
                }
                Ok(None)
            }
            ExprKind::ActorWait { timeout, after, .. }
            | ExprKind::NativeWait { timeout, after } => {
                self.expression(timeout, bindings)?;
                self.expression(after, bindings)
            }
            ExprKind::ActorReceive { matcher, after, .. } => {
                if let Some((duration, _)) = after {
                    self.expression(duration, bindings)?;
                }
                let matched = self.expression(matcher, bindings)?;
                if let Some((_, body)) = after {
                    let expired = self.expression(body, bindings)?;
                    return Ok((matched == expired).then_some(matched).flatten());
                }
                Ok(matched)
            }
            ExprKind::ActorSend {
                pid,
                value,
                options,
            } => {
                self.expression(pid, bindings)?;
                let sent = self.expression(value, bindings)?;
                if let Some(options) = options {
                    self.expression(options, bindings)?;
                    Ok(None)
                } else {
                    Ok(sent)
                }
            }
            ExprKind::ActorSaveCalls(args) => {
                for arg in args.iter() {
                    self.expression(arg, bindings)?;
                }
                Ok(None)
            }
            ExprKind::ActorHibernate { callback, body } => {
                self.expression(callback, bindings)?;
                self.expression(body, bindings)?;
                Ok(None)
            }
            ExprKind::ActorSpawn {
                callback,
                body,
                settings,
                ..
            } => {
                self.expression(callback, bindings)?;
                if let Some(settings) = settings {
                    self.expression(&settings.option_list, bindings)?;
                }
                self.expression(body, bindings)?;
                Ok(None)
            }
            ExprKind::SupervisorStart(_)
            | ExprKind::ApplicationStart(_)
            | ExprKind::ApplicationStop { .. }
            | ExprKind::ApplicationProcessOwner { .. }
            | ExprKind::GenServerStart(_)
            | ExprKind::GenServerRequest(_)
            | ExprKind::GenServerReply(_) => {
                for child in expr.children() {
                    self.expression(child, bindings)?;
                }
                Ok(None)
            }
            ExprKind::EtfServe { callback, body, .. } => {
                self.expression(callback, bindings)?;
                self.expression(body, bindings)?;
                Ok(None)
            }
            ExprKind::FunctionArity(function, arities) => {
                self.expression(function, bindings)?;
                Ok(arities
                    .first()
                    .copied()
                    .filter(|first| arities.iter().all(|arity| arity == first)))
            }
            ExprKind::ListSequence {
                operation: ListOperation::Sum,
                list,
                ..
            } => {
                let ExprKind::List { items, tail: None } = &list.kind else {
                    return Err(self.reason("list summation may exceed i64"));
                };
                let mut sum = 0i64;
                for item in items {
                    sum = sum
                        .checked_add(self.integer(item, bindings)?)
                        .ok_or_else(|| self.reason("list summation may exceed i64"))?;
                }
                Ok(Some(sum))
            }
            ExprKind::LargeInteger(_) => Err(self.reason("integer literal outside i64")),
            ExprKind::Variable(version) => Ok(bindings[version]),
            ExprKind::BitPopulation(value) => {
                self.expression(value, bindings)?;
                Ok(None)
            }
            ExprKind::BitSize {
                value, in_bytes, ..
            } => {
                self.expression(value, bindings)?;
                let bits = match &value.kind {
                    ExprKind::Binary(bytes) => bytes.len().checked_mul(8),
                    ExprKind::Bitstring { bits, .. } => Some(*bits),
                    _ => None,
                };
                Ok(bits.and_then(|bits| {
                    i64::try_from(if *in_bytes { bits.div_ceil(8) } else { bits }).ok()
                }))
            }
            ExprKind::IntegerUnary(operation, value) => {
                let value = self.integer(value, bindings)?;
                operation
                    .checked(value)
                    .map(Some)
                    .ok_or_else(|| self.reason(Adapter::IntegerUnary(*operation).name()))
            }
            ExprKind::IntegerBinary(operation, left, right) => {
                if [left, right].into_iter().any(|operand| {
                    !operand.ty.is_integer()
                        && !self
                            .program
                            .shapes
                            .alternatives(&operand.ty)
                            .iter()
                            .any(|ty| ty.is_integer())
                }) {
                    self.expression(left, bindings)?;
                    self.expression(right, bindings)?;
                    // The generated operation raises before producing an integer.
                    return Ok(Some(0));
                }
                let left = self.integer(left, bindings)?;
                let right = self.integer(right, bindings)?;
                match operation.checked(left, right) {
                    Ok(result) => Ok(Some(result)),
                    // This edge raises before producing any runtime value.
                    // Continue inspecting the emitted suffix for its own requirements.
                    Err(CheckedError::ZeroDivisor) => Ok(Some(0)),
                    Err(CheckedError::Overflow) => {
                        Err(self.reason(Adapter::IntegerBinary(*operation).name()))
                    }
                }
            }
            ExprKind::IntegerRadix {
                operation: operation @ (RadixOp::Parse | RadixOp::ParseChars),
                value,
                radix,
            } => {
                self.expression(value, bindings)?;
                let radix = match radix {
                    Some(radix) => self.integer(radix, bindings)?,
                    None => 10,
                };
                let Some(radix) = integer_radix(radix) else {
                    return Ok(Some(0));
                };
                let bytes = match &value.kind {
                    ExprKind::Binary(bytes) => bytes.clone(),
                    ExprKind::List { items, tail: None } => {
                        let mut bytes = Vec::with_capacity(items.len());
                        for item in items {
                            let byte = self.integer(item, bindings)?;
                            let Ok(byte) = u8::try_from(byte) else {
                                return Ok(Some(0));
                            };
                            bytes.push(byte);
                        }
                        bytes
                    }
                    _ => {
                        return Err(self.reason(match operation {
                            RadixOp::Parse => "runtime input to String.to_integer",
                            _ => "runtime input to List.to_integer",
                        }));
                    }
                };
                match parse_small(&bytes, radix) {
                    Ok(value) => Ok(Some(value)),
                    Err(ParseSmallError::InvalidText) => Ok(Some(0)),
                    Err(ParseSmallError::Overflow) => {
                        Err(self.reason("parsed integer may exceed i64"))
                    }
                }
            }
            ExprKind::IntegerPrefix { value, radix, .. } => {
                self.expression(value, bindings)?;
                if let Some(base) = radix {
                    self.expression(base, bindings)?;
                }
                if !self
                    .program
                    .shapes
                    .alternatives(&value.ty)
                    .iter()
                    .any(|ty| ty.is_binary())
                {
                    return Ok(None);
                }
                let radix = match radix {
                    Some(base)
                        if !self
                            .program
                            .shapes
                            .alternatives(&base.ty)
                            .iter()
                            .any(|ty| ty.is_integer()) =>
                    {
                        return Ok(None);
                    }
                    Some(base) => self.integer(base, bindings)?,
                    None => 10,
                };
                let Some(radix) = integer_radix(radix) else {
                    return Ok(None);
                };
                let ExprKind::Binary(bytes) = &value.kind else {
                    return Err(self.reason("runtime input to Integer.parse"));
                };
                if let Some(end) = digit_prefix(bytes, radix)
                    && parse_small(&bytes[..end], radix) == Err(ParseSmallError::Overflow)
                {
                    return Err(self.reason("parsed integer may exceed i64"));
                }
                Ok(None)
            }
            ExprKind::Call(id, args) => {
                let facts = args
                    .iter()
                    .map(|arg| self.expression(arg, bindings))
                    .collect::<Result<Vec<_>, _>>()?;
                self.call(id, facts)
            }
            ExprKind::TailCall { args, .. } => {
                for arg in args {
                    self.expression(arg, bindings)?;
                }
                Ok(None)
            }
            ExprKind::Case {
                subjects, clauses, ..
            } => {
                let facts = subjects
                    .iter()
                    .map(|subject| self.expression(subject, bindings))
                    .collect::<Result<Vec<_>, _>>()?;
                for clause in clauses {
                    for check in &clause.checks {
                        let mut scope = Cow::Borrowed(bindings);
                        for (version, value) in check.size_bindings() {
                            let fact = self.expression(value, bindings)?;
                            scope.to_mut().insert(*version, fact);
                        }
                        for term in check.expressions() {
                            self.expression(term, &scope)?;
                        }
                    }
                    let mut clause_bindings = bindings.clone();
                    for (version, value) in &clause.bindings {
                        self.expression(value, bindings)?;
                        let known = match &value.kind {
                            ExprKind::CaseValue { subject, steps } if steps.is_empty() => {
                                facts[*subject]
                            }
                            _ => None,
                        };
                        clause_bindings.insert(*version, known);
                    }
                    for guard in &clause.guards {
                        self.expression(guard, &clause_bindings)?;
                    }
                    self.expression(&clause.body, &clause_bindings)?;
                }
                Ok(None)
            }
            ExprKind::Block(items) => items
                .iter()
                .try_fold(None, |_, item| self.expression(item, bindings)),
            ExprKind::TryAfter { body, cleanup, .. } => {
                let result = self.expression(body, bindings)?;
                self.expression(cleanup, bindings)?;
                Ok(result)
            }
            ExprKind::TryHandle {
                body,
                success,
                rescues,
                caught,
            } => {
                self.expression(body, bindings)?;
                if let Some(success) = success {
                    self.expression(success, bindings)?;
                }
                for handler in rescues {
                    let mut scope = Cow::Borrowed(bindings);
                    if let Some(binding) = &handler.binding {
                        scope.to_mut().insert(binding.version, None);
                    }
                    self.expression(&handler.body, &scope)?;
                }
                for (_, handler) in caught {
                    self.expression(handler, bindings)?;
                }
                Ok(None)
            }
            ExprKind::Puts(value, _, _)
            | ExprKind::InspectScalar(value)
            | ExprKind::FlattenInspectionDocument { value, .. }
            | ExprKind::InspectValue { value, .. }
            | ExprKind::BuiltinExceptionMessage(_, value)
            | ExprKind::KeyExceptionMessage {
                exception: value, ..
            }
            | ExprKind::FunctionClauseMessage {
                exception: value, ..
            }
            | ExprKind::Raise(_, value, _)
            | ExprKind::Transfer(_, value, _) => {
                self.expression(value, bindings)?;
                Ok(None)
            }
            ExprKind::Compare(_, left, right)
            | ExprKind::MapKeyOrder(left, right)
            | ExprKind::Extremum(_, left, right)
            | ExprKind::StringMatch(_, left, right) => {
                self.expression(left, bindings)?;
                self.expression(right, bindings)?;
                Ok(None)
            }
            ExprKind::RangeNew { first, last, step } => {
                self.expression(first, bindings)?;
                self.expression(last, bindings)?;
                if let Some(step) = step {
                    self.expression(step, bindings)?;
                }
                Ok(None)
            }
            ExprKind::Map(_)
            | ExprKind::Join { .. }
            | ExprKind::Regex { .. }
            | ExprKind::RegexCompile { .. }
            | ExprKind::HasFunctionArity(..)
            | ExprKind::ListMember(..)
            | ExprKind::ListWrap { .. }
            | ExprKind::ListImproper(_)
            | ExprKind::ConsVariants { .. }
            | ExprKind::ForeignScope { .. }
            | ExprKind::ForeignCallback
            | ExprKind::ForeignResource
            | ExprKind::ForeignCall { .. }
            | ExprKind::RegexReplace { .. }
            | ExprKind::RegexNames(_)
            | ExprKind::RegexProgramLoaded(_)
            | ExprKind::RegexProgramImport(_)
            | ExprKind::RegexJit(..)
            | ExprKind::RegexRawRun { .. }
            | ExprKind::RegexEscape(_)
            | ExprKind::Cond(_)
            | ExprKind::ShortBoolean(_, _, _)
            | ExprKind::StrictBoolean(_, _, _)
            | ExprKind::BooleanNot(_)
            | ExprKind::Discard(_)
            | ExprKind::BadBoolean { .. }
            | ExprKind::BadMap { .. }
            | ExprKind::ForCollect { .. }
            | ExprKind::ForCustomCollect { .. }
            | ExprKind::ForYield { .. }
            | ExprKind::ForTake { .. }
            | ExprKind::ForTakeItem(_)
            | ExprKind::ForReduce { .. }
            | ExprKind::ForEnumerable { .. }
            | ExprKind::StreamConsume { .. }
            | ExprKind::ResourceConsume { .. }
            | ExprKind::ForUpdate { .. }
            | ExprKind::ForLoop { .. }
            | ExprKind::ForFilter { .. }
            | ExprKind::ListPredicate { .. }
            | ExprKind::ListDedup { .. }
            | ExprKind::BitLengthCheck { .. }
            | ExprKind::BitLiteralCheck { .. }
            | ExprKind::BitBuild(_)
            | ExprKind::BinaryPart { .. }
            | ExprKind::StringToCharlist(_)
            | ExprKind::OsGetenv { .. }
            | ExprKind::FindExecutable { .. }
            | ExprKind::ClockTime { .. }
            | ExprKind::FloatScientific(_)
            | ExprKind::ConvertTimeUnit { .. }
            | ExprKind::DeprecatedTimeUnit { .. }
            | ExprKind::SystemEnv { .. }
            | ExprKind::SplitWords(_)
            | ExprKind::AtomWords(_)
            | ExprKind::ReplacePrefix { .. }
            | ExprKind::FloatParse { .. }
            | ExprKind::RoundFloat(_)
            | ExprKind::SplitPattern { .. }
            | ExprKind::RegexSplit { .. }
            | ExprKind::TrimWhitespace(..)
            | ExprKind::StringCase { .. }
            | ExprKind::TrimPattern(..)
            | ExprKind::ListAccess(..)
            | ExprKind::StringChars(_)
            | ExprKind::AtomSpelling(_, _)
            | ExprKind::MfaText { .. }
            | ExprKind::AtomToBinary { .. }
            | ExprKind::Grapheme(..)
            | ExprKind::UnicodeCodepoint { .. }
            | ExprKind::FlatUnicodeCodepoint(..)
            | ExprKind::ImproperUnicodeCodepoint(..)
            | ExprKind::NestedUnicodeCodepoint(..)
            | ExprKind::NestedUnicodeGrapheme(..)
            | ExprKind::ErlangStringLength(..)
            | ExprKind::UnicodeTitlecase { .. }
            | ExprKind::UnicodeListTitlecase(..)
            | ExprKind::CharlistGrapheme { .. }
            | ExprKind::PosixCalendar(..)
            | ExprKind::UnicodeGrapheme { .. }
            | ExprKind::UnicodeNormalization { .. }
            | ExprKind::CompileBinaryPattern(..)
            | ExprKind::BinaryPatternNeedles { .. }
            | ExprKind::BinaryMatch(..)
            | ExprKind::StringMyersDifference(..)
            | ExprKind::JaroSimilarity { .. }
            | ExprKind::GraphemeRange { .. }
            | ExprKind::LegacyRandomSeed(..)
            | ExprKind::LegacyRandomUniform(..)
            | ExprKind::BoundedRandom(..)
            | ExprKind::RandomUniform
            | ExprKind::SeedRandom(..)
            | ExprKind::Shuffle(..)
            | ExprKind::ChardataToBinary { .. }
            | ExprKind::FloatUnary(_, _)
            | ExprKind::Math(..)
            | ExprKind::TypePredicate(_, _)
            | ExprKind::FloatBinary(_, _, _)
            | ExprKind::IntegerRadix {
                operation: RadixOp::Format | RadixOp::FormatChars,
                ..
            }
            | ExprKind::MapGet { .. }
            | ExprKind::MapGetRequired { .. }
            | ExprKind::MapReplace(_)
            | ExprKind::ValidateStructResult(_)
            | ExprKind::MapField { .. }
            | ExprKind::KeywordGet { .. }
            | ExprKind::RecursiveMapReturn { .. }
            | ExprKind::MapFetch { .. }
            | ExprKind::MapPut { .. }
            | ExprKind::MapUpdateSame { .. }
            | ExprKind::MapHasKey { .. }
            | ExprKind::MapSize { .. }
            | ExprKind::ListLength { .. }
            | ExprKind::TupleSize { .. }
            | ExprKind::Tuple(_)
            | ExprKind::List { .. }
            | ExprKind::ListAppend(..)
            | ExprKind::ListSubtract { .. }
            | ExprKind::ListMyers { .. }
            | ExprKind::Maps { .. }
            | ExprKind::ListAppendTail { .. }
            | ExprKind::ListFlatten { .. }
            | ExprKind::RecursiveList(_)
            | ExprKind::WidenImproperList(_)
            | ExprKind::Tcp(_)
            | ExprKind::FileHandle(_)
            | ExprKind::Udp(_)
            | ExprKind::Inet(_)
            | ExprKind::InetText(_)
            | ExprKind::SocketOptions(_)
            | ExprKind::HostName
            | ExprKind::SendFile(_)
            | ExprKind::DecodePacket(_)
            | ExprKind::ListDuplicate(..)
            | ExprKind::ListSequence { .. }
            | ExprKind::ListIntegerKeySort(_)
            | ExprKind::StrictFloat(..)
            | ExprKind::StringUtf8 { .. }
            | ExprKind::ListAtomParse { .. }
            | ExprKind::BinaryAtom(_)
            | ExprKind::BinaryCopy(..)
            | ExprKind::Project { .. }
            | ExprKind::Struct(_)
            | ExprKind::ListEndpoint { .. }
            | ExprKind::PersistentTermSnapshot(_)
            | ExprKind::LoggerPrimaryTransaction(_)
            | ExprKind::EnvRead { .. }
            | ExprKind::EnvWrite { .. }
            | ExprKind::EnvBatchWrite { .. }
            | ExprKind::EnvTransition { .. }
            | ExprKind::EnvIfLoaded { .. }
            | ExprKind::EnvironmentCall(_)
            | ExprKind::EnvironmentArgument { .. }
            | ExprKind::EnvironmentSuspend(_)
            | ExprKind::Dictionary { .. }
            | ExprKind::TupleSet { .. }
            | ExprKind::DynamicTupleSet(_)
            | ExprKind::ProcessInfo(_)
            | ExprKind::ActorSetGroupLeader { .. }
            | ExprKind::ActorIoInputDevice { .. }
            | ExprKind::SystemInfo(_)
            | ExprKind::WorkingDirectory(_)
            | ExprKind::HomeDirectory { .. }
            | ExprKind::ReadFile { .. }
            | ExprKind::StdioIsTerminal(_)
            | ExprKind::StandardInput { .. }
            | ExprKind::OsEnvironmentList(_)
            | ExprKind::ListDirectory { .. }
            | ExprKind::FilesystemMutation { .. }
            | ExprKind::WriteBinaryFile { .. }
            | ExprKind::CopyFile { .. }
            | ExprKind::FileTypeInfo { .. }
            | ExprKind::FileInfo(..)
            | ExprKind::ReadFileLink { .. }
            | ExprKind::WildcardFiles(_)
            | ExprKind::SafeRelativePath { .. }
            | ExprKind::FilesystemPairOperation { .. }
            | ExprKind::LocalNodes(_)
            | ExprKind::Iodata { .. }
            | ExprKind::PortableTermHash { .. }
            | ExprKind::RegistryLockIdentity(_)
            | ExprKind::UnicodeConversion(_)
            | ExprKind::ErlangRaise { .. }
            | ExprKind::ErlangAtomRaise { .. }
            | ExprKind::ErlangMatchRaise { .. }
            | ExprKind::RaiseKeyError { .. }
            | ExprKind::RaiseException { .. }
            | ExprKind::ExceptionMessage { .. }
            | ExprKind::BifArgumentError { .. }
            | ExprKind::EmptyEnumeration(_) => {
                for child in expr.children() {
                    self.expression(child, bindings)?;
                }
                Ok(None)
            }
            ExprKind::Binary(_)
            | ExprKind::RegexVersion { .. }
            | ExprKind::ActorList { .. }
            | ExprKind::ForeignCallbackArg(_)
            | ExprKind::RegexProgram { .. }
            | ExprKind::FunctionRef
            | ExprKind::ListMyersInput(_)
            | ExprKind::TryValue
            | ExprKind::Unreachable
            | ExprKind::TryReason
            | ExprKind::TryStacktrace { .. }
            | ExprKind::Bitstring { .. }
            | ExprKind::Atom(_)
            | ExprKind::Float(_)
            | ExprKind::ForItem { .. }
            | ExprKind::ForSource { .. }
            | ExprKind::EnumerableField { .. }
            | ExprKind::StreamField(_)
            | ExprKind::ForAccumulator
            | ExprKind::MapUpdateInput(_)
            | ExprKind::CustomInspectInput
            | ExprKind::CustomInspectLimit
            | ExprKind::CollectorValue(_)
            | ExprKind::ForTakeResult
            | ExprKind::BitOffset(_)
            | ExprKind::PersistentTermErase(_)
            | ExprKind::EnvValue
            | ExprKind::Argv => Ok(None),
            ExprKind::BadArity {
                arguments: value, ..
            }
            | ExprKind::UndefinedMfa {
                arguments: value, ..
            }
            | ExprKind::UndefinedExternalCall { module: value, .. }
            | ExprKind::BadFunction(value)
            | ExprKind::ActorAlive(value)
            | ExprKind::ActorIdentityText(_, value)
            | ExprKind::ActorUnregister(value)
            | ExprKind::ActorWhereis { name: value, .. }
            | ExprKind::ActorLink { pid: value, .. }
            | ExprKind::ActorTrapExit(value)
            | ExprKind::ActorAlias(Some(value))
            | ExprKind::UniqueInteger(Some(value))
            | ExprKind::ActorUnalias {
                reference: value, ..
            }
            | ExprKind::ActorDemonitor {
                reference: value, ..
            } => {
                self.expression(value, bindings)?;
                Ok(None)
            }
            ExprKind::ActorRegister { pid, name, direct } => {
                let (first, second) = if *direct { (name, pid) } else { (pid, name) };
                self.expression(first, bindings)?;
                self.expression(second, bindings)?;
                Ok(None)
            }
            ExprKind::ActorMonitor {
                target, options, ..
            } => {
                self.expression(target, bindings)?;
                if let Some(options) = options {
                    self.expression(options, bindings)?;
                }
                Ok(None)
            }
            ExprKind::ActorTimer(call) => {
                for argument in &call.args {
                    self.expression(argument, bindings)?;
                }
                Ok(None)
            }
            ExprKind::Filename(_, arguments) | ExprKind::GlobalName(_, arguments, _) => {
                for argument in arguments {
                    self.expression(argument, bindings)?;
                }
                Ok(None)
            }
            ExprKind::Ets(call) => {
                for argument in &call.args {
                    self.expression(argument, bindings)?;
                }
                Ok(None)
            }
            ExprKind::ActorExitSignal { pid, reason, .. } => {
                self.expression(pid, bindings)?;
                self.expression(reason, bindings)?;
                Ok(None)
            }
            ExprKind::ActorSelf
            | ExprKind::ActorYield
            | ExprKind::TlsProviderReady
            | ExprKind::ActorGroupLeader { .. }
            | ExprKind::ActorMakeRef
            | ExprKind::ActorAlias(None)
            | ExprKind::UniqueInteger(None)
            | ExprKind::ActorCallback
            | ExprKind::GenServerInput(_)
            | ExprKind::GenServerFailure
            | ExprKind::GenServerStopValue { .. }
            | ExprKind::SupervisorArgument(_)
            | ExprKind::ActorMessage
            | ExprKind::EtfInput(_)
            | ExprKind::RegexReplacement
            | ExprKind::RegexReplacementCapture(_)
            | ExprKind::EtfCallback => Ok(None),
            ExprKind::CaseValue { .. } => {
                if wide_bit_field(&expr.kind) {
                    return Err(self.reason("bit segment may exceed i64"));
                }
                Ok(None)
            }
        }
    }
}
