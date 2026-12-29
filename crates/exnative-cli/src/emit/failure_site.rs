//! Where the error of an expression gets its place in the source.
//!
//! A handler that reads `__STACKTRACE__` needs the place, and so does the
//! exit reason of an actor. The match names every kind of expression, so
//! that a new kind does not compile before somebody has decided.
use crate::analysis::{
    BitPart, ExprKind, MatchFailure, Projection, TypedExpr, actor_division_name,
};

pub(super) enum FailureSite {
    /// The generator adds the frame of this expression to its error.
    Frame,
    /// The expression carries its origin, or the function that it calls
    /// adds the frame.
    Origin,
    /// The report names this place, and a handler that reads the stack stops
    /// the program, since it would miss the frame of the built-in.
    Place,
    /// The same for a library function that native code replaces. As the last
    /// call of a function it has no frame of its own.
    Call,
    /// It can fail, or nobody has shown that it cannot, and its error has
    /// no frame: a handler that reads the stack then stops the program.
    /// Give the error a frame before you move a kind from here.
    Missing,
    /// It has no error of its own.
    Never,
}

pub(super) fn failure_site(expression: &TypedExpr) -> FailureSite {
    let frame = |known: bool| {
        if known {
            FailureSite::Frame
        } else {
            FailureSite::Missing
        }
    };
    match &expression.kind {
        ExprKind::ActorWait { .. }
        | ExprKind::ActorReceive { .. }
        | ExprKind::GenServerStart { .. } => {
            frame(expression.actor_timeout_failure_span().is_some())
        }
        kind @ ExprKind::IntegerBinary { .. } => frame(actor_division_name(kind).is_some()),
        ExprKind::MapHasKey {
            actor_arguments, ..
        }
        | ExprKind::MapSize {
            actor_arguments, ..
        }
        | ExprKind::ListLength {
            actor_arguments, ..
        }
        | ExprKind::TupleSize {
            actor_arguments, ..
        }
        | ExprKind::DynamicTupleElement {
            actor_arguments, ..
        }
        | ExprKind::BitSize {
            actor_arguments, ..
        }
        | ExprKind::BinaryPart {
            actor_arguments, ..
        }
        | ExprKind::AtomToBinary {
            actor_arguments, ..
        } => frame(actor_arguments.is_some()),
        kind @ ExprKind::Ets(_) => frame(kind.builtin_call().is_some()),
        ExprKind::DecodePacket(call) => frame(call.actor_arguments.is_some()),
        ExprKind::Project { projection, .. } => {
            frame(matches!(projection, Projection::ActorTupleElement { .. }))
        }
        ExprKind::MapPut {
            require_present, ..
        } => frame(*require_present),
        ExprKind::Case {
            exhaustive: true, ..
        } => FailureSite::Never,
        ExprKind::Case { failure, .. } => frame(
            matches!(
                failure,
                MatchFailure::Function(_, Some(_), _) | MatchFailure::Arithmetic(_)
            ) || (failure.actor_exception().is_some()
                && !matches!(failure, MatchFailure::WithElse(_))),
        ),
        ExprKind::BitBuild(parts) if !parts.iter().any(BitPart::may_fail) => FailureSite::Missing,
        ExprKind::BitBuild { .. }
        | ExprKind::HasFunctionArity { .. }
        | ExprKind::RegexJit(_, None)
        | ExprKind::StrictFloat { .. } => FailureSite::Place,
        ExprKind::TrimPattern { .. }
        | ExprKind::IntegerPrefix { .. }
        | ExprKind::RangeNew { .. }
        | ExprKind::ListEndpoint { .. }
        | ExprKind::ListSequence { .. }
        | ExprKind::RegexCompile { .. }
        | ExprKind::Regex { .. }
        | ExprKind::RegexReplace { .. }
        | ExprKind::RegexSplit { .. }
        | ExprKind::EmptyEnumeration(_) => FailureSite::Call,
        ExprKind::Iodata { .. }
        | ExprKind::ActorIdentityText { .. }
        | ExprKind::BadArity { .. }
        | ExprKind::BadFunction { .. }
        | ExprKind::BinaryAtom { .. }
        | ExprKind::ListAccess { .. }
        | ExprKind::IntegerRadix { .. }
        | ExprKind::BadMap { .. }
        | ExprKind::MapField { .. }
        | ExprKind::Cond { .. }
        | ExprKind::MapGetRequired { .. }
        | ExprKind::MapReplace { .. }
        | ExprKind::BinaryCopy { .. } => FailureSite::Frame,
        ExprKind::Raise { .. }
        | ExprKind::Transfer { .. }
        | ExprKind::ClockTime { .. }
        | ExprKind::ConvertTimeUnit { .. }
        | ExprKind::TailCall { .. }
        | ExprKind::BadBoolean { .. }
        | ExprKind::BifArgumentError { .. }
        | ExprKind::ErlangRaise { .. }
        | ExprKind::ErlangAtomRaise { .. }
        | ExprKind::ErlangMatchRaise { .. }
        | ExprKind::RaiseKeyError { .. }
        | ExprKind::RaiseException { .. }
        | ExprKind::Call { .. } => FailureSite::Origin,
        ExprKind::PortableTermHash { .. }
        | ExprKind::RegistryLockIdentity { .. }
        | ExprKind::RegexVersion { .. }
        | ExprKind::GlobalName { .. }
        | ExprKind::UndefinedMfa { .. }
        | ExprKind::UndefinedExternalCall { .. }
        | ExprKind::ProcessInfo { .. }
        | ExprKind::UniqueInteger { .. }
        | ExprKind::SystemInfo { .. }
        | ExprKind::LocalNodes { .. }
        | ExprKind::ForeignCall { .. }
        | ExprKind::ForeignScope { .. }
        | ExprKind::ForeignCallback
        | ExprKind::EtfCallback
        | ExprKind::EtfInput { .. }
        | ExprKind::Filename { .. }
        | ExprKind::EtfServe { .. }
        | ExprKind::ActorSetGroupLeader { .. }
        | ExprKind::Tcp { .. }
        | ExprKind::FileHandle { .. }
        | ExprKind::Udp { .. }
        | ExprKind::Inet { .. }
        | ExprKind::InetText { .. }
        | ExprKind::SocketOptions { .. }
        | ExprKind::HostName
        | ExprKind::SendFile { .. }
        | ExprKind::ActorAlias { .. }
        | ExprKind::ActorUnalias { .. }
        | ExprKind::ActorAlive { .. }
        | ExprKind::ActorRegister { .. }
        | ExprKind::ActorUnregister { .. }
        | ExprKind::ActorWhereis { .. }
        | ExprKind::ActorMonitor { .. }
        | ExprKind::ActorDemonitor { .. }
        | ExprKind::ActorTimer { .. }
        | ExprKind::ActorLink { .. }
        | ExprKind::ActorHibernate { .. }
        | ExprKind::ActorSaveCalls { .. }
        | ExprKind::ActorTrapExit { .. }
        | ExprKind::ActorExitSignal { .. }
        | ExprKind::SupervisorArgument { .. }
        | ExprKind::SupervisorStart { .. }
        | ExprKind::ApplicationStart { .. }
        | ExprKind::ApplicationStop { .. }
        | ExprKind::ApplicationProcessOwner { .. }
        | ExprKind::GenServerRequest { .. }
        | ExprKind::GenServerReply { .. }
        | ExprKind::ActorSpawn { .. }
        | ExprKind::ActorSend { .. }
        | ExprKind::NativeWait { .. }
        | ExprKind::FunctionArity { .. }
        | ExprKind::ListMember { .. }
        | ExprKind::ListImproper { .. }
        | ExprKind::ListIntegerKeySort { .. }
        | ExprKind::ListAtomParse { .. }
        | ExprKind::ListDedup { .. }
        | ExprKind::ListPredicate { .. }
        | ExprKind::ExceptionMessage { .. }
        | ExprKind::MapUpdateInput { .. }
        | ExprKind::RegexProgram { .. }
        | ExprKind::RegexNames { .. }
        | ExprKind::RegexProgramImport { .. }
        | ExprKind::RegexRawRun { .. }
        | ExprKind::RegexEscape { .. }
        | ExprKind::RegexReplacement
        | ExprKind::StringToCharlist { .. }
        | ExprKind::OsGetenv { .. }
        | ExprKind::FindExecutable { .. }
        | ExprKind::WorkingDirectory { .. }
        | ExprKind::FilesystemMutation { .. }
        | ExprKind::WriteBinaryFile { .. }
        | ExprKind::CopyFile { .. }
        | ExprKind::FileTypeInfo { .. }
        | ExprKind::FileInfo { .. }
        | ExprKind::ReadFileLink { .. }
        | ExprKind::WildcardFiles { .. }
        | ExprKind::SafeRelativePath { .. }
        | ExprKind::FilesystemPairOperation { .. }
        | ExprKind::ListDirectory { .. }
        | ExprKind::HomeDirectory { .. }
        | ExprKind::ReadFile { .. }
        | ExprKind::StandardInput { .. }
        | ExprKind::OsEnvironmentList { .. }
        | ExprKind::FloatScientific { .. }
        | ExprKind::DeprecatedTimeUnit { .. }
        | ExprKind::SystemEnv { .. }
        | ExprKind::SplitWords { .. }
        | ExprKind::AtomWords { .. }
        | ExprKind::StringMatch { .. }
        | ExprKind::ReplacePrefix { .. }
        | ExprKind::SplitPattern { .. }
        | ExprKind::TrimWhitespace { .. }
        | ExprKind::StringCase { .. }
        | ExprKind::StringChars { .. }
        | ExprKind::FloatParse { .. }
        | ExprKind::RoundFloat { .. }
        | ExprKind::Grapheme { .. }
        | ExprKind::StringUtf8 { .. }
        | ExprKind::UnicodeCodepoint { .. }
        | ExprKind::FlatUnicodeCodepoint { .. }
        | ExprKind::ImproperUnicodeCodepoint { .. }
        | ExprKind::NestedUnicodeCodepoint { .. }
        | ExprKind::NestedUnicodeGrapheme { .. }
        | ExprKind::ErlangStringLength { .. }
        | ExprKind::UnicodeTitlecase { .. }
        | ExprKind::UnicodeListTitlecase { .. }
        | ExprKind::CharlistGrapheme { .. }
        | ExprKind::PosixCalendar { .. }
        | ExprKind::UnicodeGrapheme { .. }
        | ExprKind::CompileBinaryPattern { .. }
        | ExprKind::BinaryPatternNeedles { .. }
        | ExprKind::BinaryMatch { .. }
        | ExprKind::UnicodeNormalization { .. }
        | ExprKind::UnicodeConversion { .. }
        | ExprKind::StringMyersDifference { .. }
        | ExprKind::JaroSimilarity { .. }
        | ExprKind::GraphemeRange { .. }
        | ExprKind::ChardataToBinary { .. }
        | ExprKind::IntegerUnary { .. }
        | ExprKind::FloatUnary { .. }
        | ExprKind::Math { .. }
        | ExprKind::FloatBinary { .. }
        | ExprKind::ShortBoolean { .. }
        | ExprKind::StrictBoolean { .. }
        | ExprKind::BooleanNot { .. }
        | ExprKind::Discard { .. }
        | ExprKind::KeyExceptionMessage { .. }
        | ExprKind::ForCollect { .. }
        | ExprKind::ForCustomCollect { .. }
        | ExprKind::ForTake { .. }
        | ExprKind::StreamConsume { .. }
        | ExprKind::ResourceConsume { .. }
        | ExprKind::ForSource { .. }
        | ExprKind::ForEnumerable { .. }
        | ExprKind::EnumerableField { .. }
        | ExprKind::StreamField { .. }
        | ExprKind::ForLoop { .. }
        | ExprKind::MapGet { .. }
        | ExprKind::ValidateStructResult { .. }
        | ExprKind::KeywordGet { .. }
        | ExprKind::MapFetch { .. }
        | ExprKind::Struct { .. }
        | ExprKind::TupleSet { .. }
        | ExprKind::DynamicTupleSet { .. }
        | ExprKind::ListAppend { .. }
        | ExprKind::Maps { .. }
        | ExprKind::ListSubtract { .. }
        | ExprKind::ListMyers { .. }
        | ExprKind::ListAppendTail { .. }
        | ExprKind::ListFlatten { .. }
        | ExprKind::ListDuplicate { .. }
        | ExprKind::BitPopulation { .. }
        | ExprKind::BitOffset { .. }
        | ExprKind::Puts { .. }
        | ExprKind::FlattenInspectionDocument { .. }
        | ExprKind::CustomInspectInput
        | ExprKind::CustomInspectLimit
        | ExprKind::InspectValue { .. }
        | ExprKind::BuiltinExceptionMessage { .. }
        | ExprKind::FunctionClauseMessage { .. }
        | ExprKind::EnvRead { .. }
        | ExprKind::PersistentTermErase { .. }
        | ExprKind::PersistentTermSnapshot { .. }
        | ExprKind::LoggerPrimaryTransaction { .. }
        | ExprKind::EnvWrite { .. }
        | ExprKind::EnvBatchWrite { .. }
        | ExprKind::EnvironmentCall { .. }
        | ExprKind::EnvironmentSuspend { .. }
        | ExprKind::EnvTransition { .. }
        | ExprKind::Dictionary { .. }
        | ExprKind::LegacyRandomSeed { .. }
        | ExprKind::LegacyRandomUniform { .. }
        | ExprKind::BoundedRandom { .. }
        | ExprKind::RandomUniform
        | ExprKind::SeedRandom { .. }
        | ExprKind::Shuffle { .. }
        | ExprKind::Join { .. } => FailureSite::Missing,
        ExprKind::ForeignCallbackArg { .. }
        | ExprKind::ForeignResource
        | ExprKind::ActorSelf
        | ExprKind::ActorYield
        | ExprKind::TlsProviderReady
        | ExprKind::ActorGroupLeader { .. }
        | ExprKind::ActorIoInputDevice { .. }
        | ExprKind::ActorMakeRef
        | ExprKind::ActorList { .. }
        | ExprKind::ActorCallback
        | ExprKind::GenServerInput { .. }
        | ExprKind::GenServerFailure
        | ExprKind::GenServerStopValue { .. }
        | ExprKind::ActorMessage
        | ExprKind::FunctionRef
        | ExprKind::ListWrap { .. }
        | ExprKind::TryAfter { .. }
        | ExprKind::TryHandle { .. }
        | ExprKind::TryValue
        | ExprKind::Unreachable
        | ExprKind::MapUpdateSame { .. }
        | ExprKind::TryReason
        | ExprKind::TryStacktrace { .. }
        | ExprKind::Binary { .. }
        | ExprKind::RegexJit(_, Some(_))
        | ExprKind::RegexProgramLoaded { .. }
        | ExprKind::RegexReplacementCapture { .. }
        | ExprKind::Bitstring { .. }
        | ExprKind::StdioIsTerminal { .. }
        | ExprKind::AtomSpelling { .. }
        | ExprKind::MfaText { .. }
        | ExprKind::Atom { .. }
        | ExprKind::Integer { .. }
        | ExprKind::LargeInteger { .. }
        | ExprKind::Float { .. }
        | ExprKind::Compare { .. }
        | ExprKind::MapKeyOrder { .. }
        | ExprKind::Extremum { .. }
        | ExprKind::TypePredicate { .. }
        | ExprKind::CollectorValue { .. }
        | ExprKind::ForYield { .. }
        | ExprKind::ForTakeItem { .. }
        | ExprKind::ForTakeResult
        | ExprKind::ForReduce { .. }
        | ExprKind::ForUpdate { .. }
        | ExprKind::ForAccumulator
        | ExprKind::ForFilter { .. }
        | ExprKind::ForItem { .. }
        | ExprKind::Map { .. }
        | ExprKind::Tuple { .. }
        | ExprKind::List { .. }
        | ExprKind::ListMyersInput { .. }
        | ExprKind::Variable { .. }
        | ExprKind::CaseValue { .. }
        | ExprKind::BitLengthCheck { .. }
        | ExprKind::BitLiteralCheck { .. }
        | ExprKind::Block { .. }
        | ExprKind::ConsVariants { .. }
        | ExprKind::InspectScalar { .. }
        | ExprKind::RecursiveList { .. }
        | ExprKind::WidenImproperList { .. }
        | ExprKind::RecursiveMapReturn { .. }
        | ExprKind::Argv
        | ExprKind::EnvValue
        | ExprKind::EnvironmentArgument { .. }
        | ExprKind::EnvIfLoaded { .. } => FailureSite::Never,
    }
}
