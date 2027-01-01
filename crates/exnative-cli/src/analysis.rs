mod actor_timer;
mod app_env;
mod application;
pub mod atom_words;
pub(crate) mod builtin_call;
mod capability;
mod catch;
mod empty_enumeration;
mod receive;
mod reraise;
mod source_stack;
pub use reraise::RaiseOrigin;
mod spawn;
pub use actor_timer::{TimerCall, TimerOperation};
pub use filename::{Filename, FilenameComponent, PathChardata};
mod binary_atoms;
pub use binary_atoms::{BinaryAtomCall, BinaryAtomOperation};
mod strict_float;
mod string_utf8;
pub use strict_float::StrictFloatOperation;
pub use string_utf8::StringUtf8Operation;
mod binary_functions;
mod binary_search;
mod bit_build;
mod bit_fold;
mod collectable;
mod collection_extrema;
mod collection_into;
mod collection_zip;
mod decode_packet;
pub mod dictionary;
mod discarded;
mod enumerable;
mod etf;
pub use ets::{EtsCall, EtsOperation};
pub(crate) use map_replacement::{MapReplacement, Replacement, ReplacementOrigin};
pub use tuple_set::DynamicTupleSet;
mod ets;
mod global_names;
pub(crate) const LOCAL_NODE: &str = "nonode@nohost";
pub use global_names::GlobalName;
mod ets_projection;
mod process_info;
mod process_service;
use process_service::is_process_service;
mod regex_metadata;
mod regex_raw;
pub use process_info::{ProcessInfoCall, ProcessInfoItem};
mod erlang_error;
mod exception;
mod file_info;
mod filename;
mod wildcard;
pub use wildcard::WildcardCall;
mod filesystem_mutation;
mod function_info;
pub use filesystem_mutation::{FilesystemMutation, FilesystemPairOperation};
mod calendar;
mod gen_server;
mod improper;
mod inspection;
mod literal;
use improper::{extends_argument, extends_recursive_tail, widen_improper_return};
mod io_scan;
mod iodata;
pub use iodata::IodataOperation;
mod characters;
mod known_atoms;
mod list_access;
mod list_convert;
mod list_keymap;
pub(crate) mod list_myers;
mod list_sort;
mod logger_primary;
mod make_fun;
mod map_access;
pub(crate) mod map_replacement;
pub(crate) mod map_update;
mod maps;
mod math;
mod mfa_apply;
mod never_returns;
mod optional_string_chars;
mod partial_arithmetic;
mod pattern;
#[cfg(all(test, feature = "independent"))]
pub(crate) use pattern::CASE_VISITS;
mod registry;
mod runtime_code;
mod stream;
pub(crate) mod struct_construction;
mod supervisor;
mod system_info;
pub use system_info::{
    HomeDirectory, SystemInfoCall, SystemInfoItem, SystemInfoQuery, WorkingDirectory,
};
mod file_handle;
mod given_options;
mod host_name;
mod inet;
mod inet_text;
mod send_file;
mod socket_active;
mod socket_options;
mod tail;
mod tcp;
pub use file_handle::{FileHandleCall, FileHandleOp, SeekOrigin};
pub use send_file::{SendFileCall, SendFileSource};
mod persistent_term;
mod time_units;
mod tuple_set;
mod udp;
mod undefined;
mod unicode_adapter;
mod unicode_codepoint;
mod unicode_conversion;
mod watched_reasons;
pub use file_info::FileInfoCall;
pub use unicode_codepoint::{
    FlatCodepointCall, GraphemeLengthCall, ImproperCodepointCall, NestedCodepointCall,
    NestedGraphemeCall,
};
pub use unicode_conversion::{
    DeepUnicodeLayout, UnicodeConversion, UnicodeConversionCall, UnicodeEncoding,
};

use crate::compare::Comparison;
use crate::contracts::Contract;
use crate::diagnostic::{Diagnostic, Span};
use crate::ffi::{Callback, Parameter, Prototype, Scalar, Value as CValue};
use crate::inspect_modes::{InspectColor, InspectModes};
use crate::int_checked::{BinaryOp, Unary};
use crate::numeric;
pub(crate) use capability::Capability;
mod canonical;
use crate::shapes::{Repr, Shape, Shapes, TypeKey};
use crate::type_predicate::TypePredicate;
use crate::unicode_normalization;
use crate::wire::{
    Clause, DirectFloatFrame, Expr, Function, Implementation, Node, Pattern, PatternNode, Project,
    RegexOption, StructInspection,
};
use canonical::{CanonicalTypes, Messages};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::rc::Rc;

pub use app_env::{
    EnvCell, EnvKey, EnvironmentCall, EnvironmentFailures, EnvironmentOption,
    EnvironmentPersistence,
};
pub use application::{ApplicationMode, ApplicationPlan, ApplicationStateCase};
pub use binary_search::{BinaryMatchCall, BinaryMatchKind};
pub use bit_build::{BitPart, BitPartKind};
pub use decode_packet::{DecodePacketCall, HttpLineTypes, HttpTypes, PacketType, UriTypes};
pub use dictionary::DictAction;
pub use empty_enumeration::EmptyEnumeration;
#[cfg(feature = "independent")]
pub(crate) use gen_server::directory_operation;
pub use gen_server::{
    FailureContext, GenServerStartPlan, ReplyTag, RequestKind, ServerEvent, ServerOutcome,
    ServerReply, ServerRequest, ServerStop,
};
pub use given_options::{GivenOption, OptionLiteral};
pub use inet::{InetAdapter, InetCall, InetOperation};
pub use inet_text::{InetTextAdapter, InetTextCall, InetTextOperation};
pub use inspection::InspectionDocumentLayout;
pub use maps::{MapPart, MapsOperation};
pub use math::COMPUTED as COMPUTED_MATH;
pub use math::{MathCall, MathFunction, MathLibrary};
pub use partial_arithmetic::{ArithmeticBlame, ArithmeticFailure, warnings as arithmetic_warnings};
pub use pattern::{
    BitDecoder, BitPosition, BitWidth, CaseClause, ClauseChecks, ClausePatternChecks,
    FunctionClauseAttempts, FunctionClauseMfa, MapFieldAccess, MatchCheck, MatchException,
    MatchFailure, MatchStep, StructFieldAccess,
};
pub use socket_active::{Active, SocketMessages};
pub use socket_options::{
    SocketOption, SocketOptionsAdapter, SocketOptionsCall, UNSUPPORTED_PACKET_TYPES,
};
pub use supervisor::{
    ChildId, ChildRestart, ChildShutdown, SupervisorChild, SupervisorPlan, SupervisorStrategy,
};
pub use tcp::{IpFamily, TcpAdapter, TcpCall, TcpOperation};
pub use udp::{UdpAdapter, UdpCall, UdpOperation};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct FunctionId {
    pub module: String,
    pub name: String,
    pub arity: usize,
}

impl FunctionId {
    pub fn new(module: &str, name: &str, arity: usize) -> Self {
        Self {
            module: module.into(),
            name: name.into(),
            arity,
        }
    }
}

impl fmt::Display for FunctionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}/{}", self.module, self.name, self.arity)
    }
}

pub use crate::shapes::AtomSet;

// Deliberately no Eq or Ord. Choose storage, canonical identity, or a
// semantic operation such as overlap at each use.
#[derive(Clone, Copy, Debug)]
pub enum Type {
    Binary,
    Bitstring,
    BinaryList,
    Atom(AtomSet),
    Integer,
    Float,
    Shape(crate::shapes::ShapeId),
}

impl Type {
    /// Any atom. Test for atoms with `is_atom`, never by comparing with this:
    /// an atom set is an atom too.
    pub const ATOM: Self = Self::Atom(AtomSet::ANY);

    pub fn is_atom(self) -> bool {
        matches!(self, Self::Atom(_))
    }

    pub fn is_integer(self) -> bool {
        matches!(self, Self::Integer)
    }

    pub fn is_float(self) -> bool {
        matches!(self, Self::Float)
    }

    pub fn is_binary(self) -> bool {
        matches!(self, Self::Binary)
    }

    pub fn is_binary_list(self) -> bool {
        matches!(self, Self::BinaryList)
    }

    /// Test the bitstring variant alone. Use is_bit_sequence for both
    /// binary and bitstring inputs.
    pub fn is_bitstring_type(self) -> bool {
        matches!(self, Self::Bitstring)
    }

    pub fn is_bit_sequence(self) -> bool {
        matches!(self, Self::Binary | Self::Bitstring)
    }

    pub fn comparison_rank(self) -> Option<u8> {
        match self {
            Self::Integer | Self::Float => Some(0),
            Self::Atom(_) => Some(1),
            Self::Binary | Self::Bitstring => Some(2),
            Self::BinaryList | Self::Shape(_) => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Iteration {
    ListMap,
    ListKeyMap(usize),
    EnumMap,
    EnumMapJoin,
    EnumFlatMap,
    EnumEach,
    EnumFilter,
    MapNew,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ActorSpawnMode {
    Plain,
    Monitor,
    Link,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum EtfPayload {
    Int64,
    Integer,
    Binary,
    Atom,
    Term,
}

impl EtfPayload {
    pub fn scalar_type(self) -> Option<Type> {
        match self {
            Self::Int64 | Self::Integer => Some(Type::Integer),
            Self::Binary => Some(Type::Binary),
            Self::Atom => Some(Type::ATOM),
            Self::Term => None,
        }
    }
}

pub enum EtfSchema {
    Int64,
    Integer,
    Binary,
    Atom(Vec<String>),
    Tuple(Vec<EtfSchema>),
    List(Box<EtfSchema>),
    Map {
        key: Box<EtfSchema>,
        key_type: Type,
        value: Box<EtfSchema>,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum RandomOp {
    LegacySeed,
    LegacyUniform,
    Uniform,
    Bounded,
    Seed,
    Shuffle,
}

#[derive(Clone, Copy)]
pub enum RandomAlgorithm {
    Exs64,
    Exsss,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ActorIdentityKind {
    Pid,
    Reference,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum AtomSpelling {
    Literal,
    Key,
    RemoteCall,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Adapter {
    Tcp(TcpAdapter),
    Udp(UdpAdapter),
    Inet(InetAdapter),
    InetText(InetTextAdapter),
    SocketOptions(SocketOptionsAdapter),
    InetFormatError,
    HostName,
    SendFile(&'static str),
    SendFileTo(SendFileSource),
    DecodePacket,
    Enumerable(enumerable::Callback),
    EnumerableFunctionReduce,
    Random(RandomOp),
    ForeignCall,
    ForeignSharedCall,
    ForeignWithHandle,
    EtfServe(EtfPayload),
    /// erlang:node/0 and node/1: native programs are not distributed.
    Node {
        argument: bool,
    },
    ActorSelf,
    ActorYield,
    TlsProviderReady,
    ActorGroupLeader {
        kernel: bool,
    },
    IoInputDevice,
    IoScanCallback,
    IoScanDispatch,
    ActorSetGroupLeader {
        elixir: bool,
    },
    ActorMakeRef,
    ActorIdentityText(ActorIdentityKind),
    ActorAlias {
        options: bool,
    },
    ActorUnalias,
    ActorAlive,
    ActorRegister {
        direct: bool,
    },
    ActorUnregister,
    ActorWhereis {
        direct: bool,
    },
    ActorList {
        names: bool,
        elixir: bool,
    },
    ActorInfo {
        elixir: bool,
        defaults: bool,
    },
    ActorMonitor {
        direct: bool,
        options: bool,
    },
    ActorDemonitor {
        options: bool,
    },
    ActorTimer(TimerOperation),
    ActorSpawn {
        mode: ActorSpawnMode,
        mfa: bool,
        options: bool,
    },
    ActorLink {
        unlink: bool,
    },
    ActorHibernate,
    ActorSaveCalls,
    ActorTrapExit,
    ActorExitSignal,
    ActorSend {
        options: bool,
    },
    SupervisorStart {
        otp: bool,
        three: bool,
    },
    GenServer(gen_server::Operation),
    Puts {
        device: bool,
    },
    StandardFileWrite,
    FileHandle(FileHandleOp),
    PublicFileOpen {
        arity: usize,
        bang: bool,
    },
    StdioIsTerminal,
    StandardInput {
        count: bool,
        latin1: bool,
    },
    WriteChars {
        device: bool,
        string_chars: bool,
        host: bool,
    },
    IoInspect {
        options: bool,
    },
    IoInspectDevice,
    Inspect {
        options: bool,
    },
    InspectConcat,
    InspectBreak {
        separator: bool,
    },
    InspectGroup,
    InspectNest {
        explicit_mode: bool,
    },
    ExceptionMessage,
    Argv,
    ApplicationStart {
        arity: usize,
        call: application::StartCall,
        erlang: bool,
    },
    ApplicationStop {
        erlang: bool,
    },
    ApplicationEnv(app_env::EnvOp),
    ApplicationMetadata(application::MetadataQuery),
    Dictionary(dictionary::DictOp),
    PersistentTerm(persistent_term::Op),
    LoggerPrimary(logger_primary::Op),
    CaughtStackPrefix,
    Join {
        separator: bool,
    },
    IodataToBinary,
    IodataLength,
    ListToBinary,
    IoChardataToString,
    FileErrorFunction(&'static str),
    FilesystemMutation(FilesystemMutation),
    WriteFile(usize),
    WriteBinaryFile,
    CopyFile(bool),
    FileTypeInfo {
        follow: bool,
        options: bool,
    },
    ReadFileLink,
    WildcardFiles,
    SafeRelativePath,
    FilesystemPairOperation(FilesystemPairOperation),
    ListDirectory {
        public: bool,
        with_path: bool,
    },
    RangeNew {
        step: bool,
    },
    SplitWords,
    StringMatch(StringMatch),
    ReplacePrefix,
    SplitPattern {
        options: bool,
        regex_first: bool,
    },
    TrimWhitespace(TrimOp),
    StringCase {
        transform: StringCaseTransform,
        has_mode: bool,
    },
    TrimPattern(TrimOp),
    Iterate(Iteration),
    EnumReduce,
    EnumFromSource(&'static str),
    EnumFinite(&'static str),
    EnumOrdering(&'static str),
    EnumIndexing(&'static str),
    EnumExtrema(&'static str),
    CollectionChunk(&'static str),
    CollectionInto(&'static str),
    CollectionZip(&'static str),
    StreamCycleTimers(&'static str),
    MapSetFromSource(&'static str),
    ListAccess(ListAccess),
    StringToCharlist,
    OsGetenv(bool),
    OsEnvironmentList(bool),
    SystemEnvironmentList,
    OsFindExecutable(bool),
    SystemFindExecutable,
    WorkingDirectory(bool),
    HomeDirectory(HomeDirectory),
    ReadFile {
        public: bool,
        options: bool,
    },
    SystemEnv(SystemEnvOp),
    Grapheme(GraphemeOp),
    UnicodeCodepoint,
    UnicodeGrapheme,
    ErlangStringLength,
    BinaryFunction(&'static str),
    Filename {
        operation: Filename,
        path: bool,
    },
    Ets(EtsOperation),
    GlobalName(GlobalName),
    AccessFunction(&'static str),
    KernelPathFunction(&'static str),
    StringUnicodeFunction(&'static str),
    StringUtf8(StringUtf8Operation),
    StringSplitter {
        options: bool,
    },
    StringReplace {
        options: bool,
    },
    RegistryFunction(&'static str),
    CompileBinaryPattern,
    BinaryPatternNeedles,
    BinaryMatch(BinaryMatchKind),
    UnicodeNormalization(unicode_normalization::Form),
    UnicodeConversion(UnicodeConversion),
    StringMyersDifference,
    UnicodeTitlecase,
    PosixCalendar(PosixCalendar),
    CalendarUnixFunction(&'static str),
    FileInfo,
    FileInfoFunction(&'static str),
    JaroSimilarity {
        public: bool,
    },
    GraphemeRange(GraphemeRange),
    Regex(RegexCall),
    RegexField {
        options: bool,
    },
    RegexNames,
    RegexPattern,
    RegexInspect,
    RegexRawRun {
        options: bool,
    },
    RegexImport,
    RegexJit,
    RegexTryJit,
    RegexLoaded,
    RegexVersion {
        elixir: bool,
    },
    RegexEscape,
    RegexReplace {
        options: bool,
    },
    CompileRegex {
        raising: bool,
        options: bool,
        erlang: bool,
    },
    BinaryContains,
    StringChars,
    ListChars,
    OptionalStringChars,
    AtomSpelling,
    MfaText,
    AtomToBinary,
    // erlang:atom_to_list/1, to which Elixir's compiler inlines
    // Atom.to_charlist/1: the atom's name as a charlist.
    AtomToCharlist,
    FloatParse,
    Round,
    // erlang:float_to_binary/1, or float_to_list/1 when `list`.
    FloatScientific {
        list: bool,
    },
    FloatToString {
        erlang: bool,
    },
    ListToString,
    ListToCharlist,
    BooleanNot,
    ErlangError,
    ErlangErrorArgs,
    ErlangReraise,
    MessageException(RaiseKind),
    NormalizeRaise,
    UnicodeConversionException,
    FunctionIdentity,
    FunctionInfo {
        elixir: bool,
    },
    FunctionMfa,
    FunctionExported,
    EnsureModule {
        api: &'static str,
        predicate: bool,
    },
    FunctionCapture {
        elixir: bool,
    },
    HasFunctionArity,
    FunctionApply,
    MfaApply,
    CalendarCallback(calendar::Callback),
    ListPredicate(ListPredicate),
    ListMember,
    ListMyers {
        nested: bool,
    },
    ListKeySort,
    ListKeyMap,
    ListWrap,
    ListToTuple,
    ListToTupleWidth(usize),
    ListImproper,
    ListDedup,
    Transfer(TransferKind),
    IntegerUnary(Unary),
    IntegerBinary(BinaryOp),
    FloatUnary(Unary),
    FloatBinary(FloatOp),
    Math(MathFunction),
    ParseInteger,
    ParseIntegerRadix,
    ParseIntegerChars {
        explicit: bool,
    },
    StrictFloat(StrictFloatOperation),
    ParseAtomChars {
        existing: bool,
    },
    BinaryAtom(BinaryAtomOperation),
    ParseIntegerPrefix {
        explicit: bool,
    },
    FormatInteger,
    FormatIntegerRadix,
    // Monotonic and wall clocks, with a unit when `unit`.
    ClockTime {
        clock: Clock,
        unit: bool,
    },
    ConvertTimeUnit,
    SystemTime(time_units::SystemTime),
    DeprecatedTimeUnit,
    SystemInfo(SystemInfoQuery),
    LocalNodes(bool),
    NodeAlive,
    PortableTermHash(bool),
    RegistryLockIdentity,
    UniqueInteger(bool),
    // erlang:integer_to_list/1,2, to which Elixir's compiler inlines
    // Integer.to_charlist/1,2: the formatted digits as a charlist.
    FormatIntegerCharlist,
    FormatIntegerCharlistRadix,
    Compare(Comparison),
    Extremum {
        max: bool,
    },
    TypePredicate(TypePredicate),
    ShortBoolean(BooleanOp),
    StrictBoolean(StrictBoolean),
    MapGet,
    MapGetDefault,
    MapGetDefaultRaw,
    // maps:get/2, which raises a key error for an absent key.
    MapGetRequired {
        erlang: bool,
    },
    MapReplace {
        preserve_struct_tag: bool,
    },
    MapReplacePresent,
    ValidateStructResult,
    MapFetchRequired,
    AccessGet {
        default: bool,
    },
    KeywordGet {
        default: bool,
    },
    MapFetch {
        key_first: bool,
    },
    MapPut {
        map_first: bool,
    },
    MapHasKey(MapKeyCall),
    MapsFromList,
    Maps(MapsOperation),
    MapKeyOrder,
    MapSize,
    ListLength,
    ListEndpoint(ListEnd, ListFallback),
    ListAppend,
    ListSubtract,
    ListFlatten {
        tail: bool,
    },
    ListDuplicate,
    ListSequence(ListOperation),
    StreamIterate,
    StreamUnfold,
    StreamResource,
    StreamTake,
    StreamTransform(stream::Stage),
    StreamFromSource(&'static str),
    StreamComposition(&'static str),
    BinaryCopyOnce,
    BinaryCopy,
    TupleSize,
    TupleElement,
    ErlangElement,
    TupleSetElement {
        zero_based: bool,
    },
    BifArgumentError,
    BifEmptyEnumeration,
    BifInspectEnumerable,
    BifKeysortFirst,
    BifMapUpdate,
    BifMapPathUpdate,
    BifOnError,
    BifCollectableOpen,
    BifCollectablePrepend,
    CollectableInto,
    BitSize,
    ByteSize,
    BinaryPart,
    BinaryPartPair,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ListEnd {
    First,
    Last,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ListFallback {
    Nil,
    Default,
    Raise,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ListOperation {
    Reverse,
    Sum,
    Count,
    ToList,
    Sort,
    Uniq,
    Min,
    Max,
    Take,
    DropExact(u64),
    Fetch,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum StreamOperation {
    Take,
    Fetch,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ResourceMode {
    Resource,
    Unfold,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ListPredicate {
    FindIndex,
    SplitWith,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum FloatOp {
    Add,
    Subtract,
    Multiply,
    Divide,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RadixOp {
    Parse,
    ParseChars,
    Format,
    FormatChars,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum StrictBoolean {
    And,
    Or,
    Xor,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum BooleanOp {
    And,
    Or,
}

impl BooleanOp {
    pub fn name(self) -> &'static str {
        match self {
            Self::And => "and",
            Self::Or => "or",
        }
    }
}

impl FloatOp {
    pub fn symbol(self) -> char {
        match self {
            Self::Add => '+',
            Self::Subtract => '-',
            Self::Multiply => '*',
            Self::Divide => '/',
        }
    }
}

/// True when native analysis handles the call without the library definition.
pub fn capture_boundary(module: &str, name: &str, arity: usize, target: Target) -> bool {
    let id = FunctionId::new(module, name, arity);
    Adapter::from_call(&id).is_some()
        || runtime_code::needs_runtime_code(&id)
        || (target == Target::Native && is_process_service(&id))
}

impl Adapter {
    fn from_call(id: &FunctionId) -> Option<Self> {
        if let Some(operation) = gen_server::Operation::resolve(id) {
            return Some(Self::GenServer(operation));
        }
        match (id.module.as_str(), id.name.as_str(), id.arity) {
            ("ets", function, arity) => EtsOperation::resolve(function, arity).map(Self::Ets),
            ("global", "register_name", 2) => Some(Self::GlobalName(GlobalName::Register)),
            ("global", "whereis_name", 1) => Some(Self::GlobalName(GlobalName::Lookup)),
            ("global", "unregister_name", 1) => Some(Self::GlobalName(GlobalName::Unregister)),
            ("ExNative.ETF", "serve_int64", 1) => Some(Self::EtfServe(EtfPayload::Int64)),
            ("ExNative.ETF", "serve_integer", 1) => Some(Self::EtfServe(EtfPayload::Integer)),
            ("ExNative.ETF", "serve_binary", 1) => Some(Self::EtfServe(EtfPayload::Binary)),
            ("ExNative.ETF", "serve_atom", 2) => Some(Self::EtfServe(EtfPayload::Atom)),
            ("ExNative.ETF", "serve_term", 2) => Some(Self::EtfServe(EtfPayload::Term)),
            (module @ ("Supervisor" | "supervisor"), "start_link", n @ (2 | 3)) => {
                Some(Self::SupervisorStart {
                    otp: module == "supervisor",
                    three: n == 3,
                })
            }
            ("random", "seed", 1) => Some(Self::Random(RandomOp::LegacySeed)),
            ("random", "uniform", 1) => Some(Self::Random(RandomOp::LegacyUniform)),
            ("rand", "seed", 2) => Some(Self::Random(RandomOp::Seed)),
            ("rand", "uniform", 0) => Some(Self::Random(RandomOp::Uniform)),
            ("rand", "uniform", 1) => Some(Self::Random(RandomOp::Bounded)),
            ("Enum", "shuffle", 1) => Some(Self::Random(RandomOp::Shuffle)),
            ("erlang" | "Kernel", "max", 2) => Some(Self::Extremum { max: true }),
            ("erlang" | "Kernel", "min", 2) => Some(Self::Extremum { max: false }),
            ("ExNative.FFI", "call", 2) => Some(Self::ForeignCall),
            ("ExNative.FFI", "call_shared", 3) => Some(Self::ForeignSharedCall),
            ("ExNative.FFI", "with_handle", 4) => Some(Self::ForeignWithHandle),
            ("IO", "puts", 1) => Some(Self::Puts { device: false }),
            ("IO", "puts", 2) => Some(Self::Puts { device: true }),
            ("file", "write", 2) => Some(Self::StandardFileWrite),
            ("file", "open", 2) => Some(Self::FileHandle(FileHandleOp::Open)),
            ("exnative_bif", "cooked_file_descriptor", 3) => {
                Some(Self::FileHandle(FileHandleOp::CookedDescriptor))
            }
            ("exnative_bif", "raw_binary_file_descriptor", 3) => {
                Some(Self::FileHandle(FileHandleOp::BinaryDescriptor))
            }
            ("exnative_bif", "raw_list_file_descriptor", 3) => {
                Some(Self::FileHandle(FileHandleOp::ListDescriptor))
            }
            ("exnative_bif", "cooked_file_read_utf8", 2) => {
                Some(Self::FileHandle(FileHandleOp::ReadUtf8))
            }
            ("exnative_bif", "raw_file_write", 2) => Some(Self::FileHandle(FileHandleOp::Write)),
            ("exnative_bif", "raw_file_check_owner", 1) => {
                Some(Self::FileHandle(FileHandleOp::CheckOwner))
            }
            ("file", "close", 1) => Some(Self::FileHandle(FileHandleOp::Close)),
            ("file", "sync", 1) => Some(Self::FileHandle(FileHandleOp::Sync { data_only: false })),
            ("file", "datasync", 1) => {
                Some(Self::FileHandle(FileHandleOp::Sync { data_only: true }))
            }
            ("file", "pread", 3) => Some(Self::FileHandle(FileHandleOp::Pread)),
            ("file", "position", 2) => Some(Self::FileHandle(FileHandleOp::Position)),
            ("exnative_bif", "stdio_is_terminal", 1) => Some(Self::StdioIsTerminal),
            ("ExNative.Native.StandardInput", "read_line", 1) => Some(Self::StandardInput {
                count: false,
                latin1: false,
            }),
            ("ExNative.Native.StandardInput", "read_chars", 2) => Some(Self::StandardInput {
                count: true,
                latin1: false,
            }),
            ("ExNative.Native.StandardInput", "read_binary_line", 1) => Some(Self::StandardInput {
                count: false,
                latin1: true,
            }),
            ("ExNative.Native.StandardInput", "read_binary_chars", 2) => {
                Some(Self::StandardInput {
                    count: true,
                    latin1: true,
                })
            }
            ("IO", "write", arity @ (1 | 2)) => Some(Self::WriteChars {
                device: arity == 2,
                string_chars: true,
                host: false,
            }),
            ("io", "put_chars", arity @ (1 | 2)) => Some(Self::WriteChars {
                device: arity == 2,
                string_chars: false,
                host: false,
            }),
            ("exnative_bif", "host_put_chars", 2) => Some(Self::WriteChars {
                device: true,
                string_chars: false,
                host: true,
            }),
            ("IO", "inspect", 1) => Some(Self::IoInspect { options: false }),
            ("IO", "inspect", 2) => Some(Self::IoInspect { options: true }),
            ("IO", "inspect", 3) => Some(Self::IoInspectDevice),
            ("Kernel", "inspect", arity @ (1 | 2)) => Some(Self::Inspect {
                options: arity == 2,
            }),
            ("Inspect.Algebra", "concat", 2) => Some(Self::InspectConcat),
            ("Inspect.Algebra", "break", arity @ (0 | 1)) => Some(Self::InspectBreak {
                separator: arity == 1,
            }),
            ("Inspect.Algebra", "group", 1) => Some(Self::InspectGroup),
            ("Inspect.Algebra", "nest", arity @ (2 | 3)) => Some(Self::InspectNest {
                explicit_mode: arity == 3,
            }),
            ("Exception", "message", 1) => Some(Self::ExceptionMessage),
            ("System", "argv", 0) => Some(Self::Argv),
            (
                module @ ("Application" | "application"),
                name @ ("start" | "ensure_started" | "ensure_all_started"),
                arity @ (1 | 2),
            ) => Some(Self::ApplicationStart {
                arity,
                call: application::StartCall::resolve(name),
                erlang: module == "application",
            }),
            ("application", "ensure_all_started", 3) => Some(Self::ApplicationStart {
                arity: 3,
                call: application::StartCall::Dependencies,
                erlang: true,
            }),
            (module @ ("Application" | "application"), "stop", 1) => Some(Self::ApplicationStop {
                erlang: module == "application",
            }),
            ("Application", "spec", 2) => {
                Some(Self::ApplicationMetadata(application::MetadataQuery::Spec))
            }
            ("Application", "spec", 1) => Some(Self::ApplicationMetadata(
                application::MetadataQuery::AllSpec,
            )),
            ("Application", "get_application", 1) => {
                Some(Self::ApplicationMetadata(application::MetadataQuery::Owner))
            }
            ("Application", name, arity) => {
                app_env::EnvOp::resolve(name, arity).map(Self::ApplicationEnv)
            }
            ("application", "get_key", 2) => Some(Self::ApplicationMetadata(
                application::MetadataQuery::ErlangSpec,
            )),
            ("application", "get_all_key", 1) => Some(Self::ApplicationMetadata(
                application::MetadataQuery::ErlangAllSpec,
            )),
            ("application", "get_application", 1) => Some(Self::ApplicationMetadata(
                application::MetadataQuery::ErlangOwner,
            )),
            ("application", "get_application", 0) => Some(Self::ApplicationMetadata(
                application::MetadataQuery::ErlangCurrentOwner,
            )),
            ("application", "get_env", 2) => Some(Self::ApplicationEnv(app_env::EnvOp::ErlangGet)),
            ("application", "get_all_env", 1) => {
                Some(Self::ApplicationEnv(app_env::EnvOp::ErlangGetAll))
            }
            ("application", "get_env", 3) => {
                Some(Self::ApplicationEnv(app_env::EnvOp::ErlangGetDefault))
            }
            ("application", "set_env", arity @ (3 | 4)) => {
                Some(Self::ApplicationEnv(app_env::EnvOp::Put {
                    erlang: true,
                    options: arity == 4,
                }))
            }
            ("application", "set_env", arity @ (1 | 2)) => {
                Some(Self::ApplicationEnv(app_env::EnvOp::Batch {
                    erlang: true,
                    options: arity == 2,
                }))
            }
            ("application", "unset_env", arity @ (2 | 3)) => {
                Some(Self::ApplicationEnv(app_env::EnvOp::Delete {
                    erlang: true,
                    options: arity == 3,
                }))
            }
            ("application", "load", 1) => {
                Some(Self::ApplicationEnv(app_env::EnvOp::Load { erlang: true }))
            }
            ("application", "unload", 1) => Some(Self::ApplicationEnv(app_env::EnvOp::Unload {
                erlang: true,
            })),
            (
                "exnative_bif",
                name @ ("logger_primary_read"
                | "logger_primary_write"
                | "logger_primary_transaction"
                | "logger_module_levels_read"
                | "logger_module_levels_write"
                | "logger_handlers_read"
                | "logger_handlers_write"),
                1,
            ) => logger_primary::Op::resolve(name).map(Self::LoggerPrimary),
            ("exnative_bif", "caught_stack_prefix", 2) => Some(Self::CaughtStackPrefix),
            ("persistent_term", name, arity) => {
                persistent_term::Op::resolve(name, arity).map(Self::PersistentTerm)
            }
            ("sys", "suspend", 1) => Some(Self::ApplicationEnv(app_env::EnvOp::Suspend)),
            ("sys", "resume", 1) => Some(Self::ApplicationEnv(app_env::EnvOp::Resume)),
            ("math", name, arity) => MathFunction::resolve(name, arity).map(Self::Math),
            ("inet", name, arity) if let Some(adapter) = InetAdapter::resolve(name, arity) => {
                Some(Self::Inet(adapter))
            }
            ("inet", name, arity) if let Some(adapter) = InetTextAdapter::resolve(name, arity) => {
                Some(Self::InetText(adapter))
            }
            ("inet", name, arity)
                if let Some(adapter) = SocketOptionsAdapter::resolve(name, arity) =>
            {
                Some(Self::SocketOptions(adapter))
            }
            ("file", "sendfile", 2) => Some(Self::SendFile("file.sendfile/2")),
            ("file", "sendfile", 5) => Some(Self::SendFile("file.sendfile/5")),
            ("exnative_bif", "send_file", 2) => Some(Self::SendFileTo(SendFileSource::Path)),
            ("exnative_bif", "send_file", 4) => Some(Self::SendFileTo(SendFileSource::Handle)),
            ("inet", "format_error", 1) => Some(Self::InetFormatError),
            ("inet", "gethostname", 0) => Some(Self::HostName),
            (module @ ("gen_tcp" | "inet"), name, arity) => {
                TcpAdapter::resolve(module, name, arity).map(Self::Tcp)
            }
            ("gen_udp", name, arity) => UdpAdapter::resolve(name, arity).map(Self::Udp),
            ("erlang" | "Kernel", "self", 0) => Some(Self::ActorSelf),
            ("erlang", "yield", 0) => Some(Self::ActorYield),
            ("exnative_bif", "tls_provider_ready", 0) => Some(Self::TlsProviderReady),
            ("erlang", "decode_packet", 3) => Some(Self::DecodePacket),
            ("erlang", "group_leader", 0) => Some(Self::ActorGroupLeader { kernel: false }),
            ("exnative_bif", "kernel_group_leader", 0) => {
                Some(Self::ActorGroupLeader { kernel: true })
            }
            ("exnative_bif", "io_input_device", 1) => Some(Self::IoInputDevice),
            ("exnative_bif", "io_scan_callback", 3) => Some(Self::IoScanCallback),
            ("exnative_bif", "io_scan_dispatch", 4) => Some(Self::IoScanDispatch),
            ("erlang", "group_leader", 2) => Some(Self::ActorSetGroupLeader { elixir: false }),
            ("Process", "group_leader", 2) => Some(Self::ActorSetGroupLeader { elixir: true }),
            ("erlang" | "Kernel", "node", 0) => Some(Self::Node { argument: false }),
            ("erlang" | "Kernel", "node", 1) => Some(Self::Node { argument: true }),
            ("Node", "self", 0) => Some(Self::Node { argument: false }),
            ("erlang", "nodes", arity @ (0 | 1)) | ("Node", "list", arity @ (0 | 1)) => {
                Some(Self::LocalNodes(arity == 1))
            }
            ("erlang", "is_alive", 0) | ("Node", "alive?", 0) => Some(Self::NodeAlive),
            ("erlang" | "Kernel", "make_ref", 0) => Some(Self::ActorMakeRef),
            ("erlang", "pid_to_list", 1) => Some(Self::ActorIdentityText(ActorIdentityKind::Pid)),
            ("erlang", "ref_to_list", 1) => {
                Some(Self::ActorIdentityText(ActorIdentityKind::Reference))
            }
            ("erlang", "alias", arity @ (0 | 1)) => Some(Self::ActorAlias {
                options: arity == 1,
            }),
            ("erlang", "unalias", 1) => Some(Self::ActorUnalias),
            (module @ ("erlang" | "Process"), name, arity)
                if dictionary::DictOp::resolve(module, name, arity).is_some() =>
            {
                dictionary::DictOp::resolve(module, name, arity).map(Self::Dictionary)
            }
            ("erlang", "is_process_alive", 1) | ("Process", "alive?", 1) => Some(Self::ActorAlive),
            ("Process", "register", 2) => Some(Self::ActorRegister { direct: false }),
            ("erlang", "register", 2) => Some(Self::ActorRegister { direct: true }),
            ("Process" | "erlang", "unregister", 1) => Some(Self::ActorUnregister),
            ("Process", "whereis", 1) => Some(Self::ActorWhereis { direct: false }),
            ("erlang", "whereis", 1) => Some(Self::ActorWhereis { direct: true }),
            ("erlang", "processes", 0) => Some(Self::ActorList {
                names: false,
                elixir: false,
            }),
            ("erlang", "registered", 0) => Some(Self::ActorList {
                names: true,
                elixir: false,
            }),
            ("Process", "list", 0) => Some(Self::ActorList {
                names: false,
                elixir: true,
            }),
            ("Process", "registered", 0) => Some(Self::ActorList {
                names: true,
                elixir: true,
            }),
            ("erlang", "process_info", arity @ (1 | 2)) => Some(Self::ActorInfo {
                elixir: false,
                defaults: arity == 1,
            }),
            ("Process", "info", arity @ (1 | 2)) => Some(Self::ActorInfo {
                elixir: true,
                defaults: arity == 1,
            }),
            ("Process", "monitor", arity @ (1 | 2)) => Some(Self::ActorMonitor {
                direct: false,
                options: arity == 2,
            }),
            ("erlang", "monitor", arity @ (2 | 3)) => Some(Self::ActorMonitor {
                direct: true,
                options: arity == 3,
            }),
            (
                "erlang",
                name @ ("send_after" | "start_timer" | "read_timer" | "cancel_timer"),
                arity,
            ) => TimerOperation::resolve(name, arity).map(Self::ActorTimer),
            ("Process" | "erlang", "demonitor", 1) => Some(Self::ActorDemonitor { options: false }),
            ("Process" | "erlang", "demonitor", 2) => Some(Self::ActorDemonitor { options: true }),
            ("erlang" | "Kernel", "spawn" | "spawn_monitor" | "spawn_link", 1 | 3) => {
                let mode = match id.name.as_str() {
                    "spawn_monitor" => ActorSpawnMode::Monitor,
                    "spawn_link" => ActorSpawnMode::Link,
                    _ => ActorSpawnMode::Plain,
                };
                Some(Self::ActorSpawn {
                    mode,
                    mfa: id.arity == 3,
                    options: false,
                })
            }
            ("erlang", "spawn_opt", 2 | 4) | ("Process", "spawn", 2 | 4) => {
                Some(Self::ActorSpawn {
                    mode: ActorSpawnMode::Plain,
                    mfa: id.arity == 4,
                    options: true,
                })
            }
            ("Process" | "erlang", "link", 1) => Some(Self::ActorLink { unlink: false }),
            ("Process" | "erlang", "unlink", 1) => Some(Self::ActorLink { unlink: true }),
            ("Process" | "erlang", "hibernate", 3) => Some(Self::ActorHibernate),
            ("Process", "flag", 3) | ("erlang", "process_flag", 3) => Some(Self::ActorSaveCalls),
            ("Process", "flag", 2) | ("erlang", "process_flag", 2) => Some(Self::ActorTrapExit),
            ("Process" | "erlang", "exit", 2) => Some(Self::ActorExitSignal),
            ("erlang" | "Kernel", "send", 2) => Some(Self::ActorSend { options: false }),
            ("erlang", "send", 3) => Some(Self::ActorSend { options: true }),
            ("Enum", "join", 1) => Some(Self::Join { separator: false }),
            ("Enum", "join", 2) => Some(Self::Join { separator: true }),
            ("erlang", "iolist_to_binary", 1) | ("IO", "iodata_to_binary", 1) => {
                Some(Self::IodataToBinary)
            }
            ("erlang", "iolist_size", 1) | ("IO", "iodata_length", 1) => Some(Self::IodataLength),
            ("erlang", "list_to_binary", 1) => Some(Self::ListToBinary),
            ("IO", "chardata_to_string", 1) => Some(Self::IoChardataToString),
            ("Range", "new", 2) => Some(Self::RangeNew { step: false }),
            ("Range", "new", 3) => Some(Self::RangeNew { step: true }),
            ("String", "to_charlist", 1) => Some(Self::StringToCharlist),
            ("os", "getenv", arity @ (1 | 2)) => Some(Self::OsGetenv(arity == 2)),
            ("os", "getenv", 0) => Some(Self::OsEnvironmentList(false)),
            ("os", "env", 0) => Some(Self::OsEnvironmentList(true)),
            ("System", "get_env", 0) => Some(Self::SystemEnvironmentList),
            ("os", "find_executable", 1) => Some(Self::OsFindExecutable(false)),
            ("os", "find_executable", 2) => Some(Self::OsFindExecutable(true)),
            ("System", "find_executable", 1) => Some(Self::SystemFindExecutable),
            ("init", "get_argument", 1) => Some(Self::HomeDirectory(HomeDirectory::Startup)),
            ("System", "user_home", 0) => Some(Self::HomeDirectory(HomeDirectory::Optional)),
            ("System", "user_home!", 0) => Some(Self::HomeDirectory(HomeDirectory::Required)),
            ("file", "get_cwd", 0) => Some(Self::WorkingDirectory(false)),
            ("File", "cwd", 0) => Some(Self::WorkingDirectory(true)),
            ("file", "format_error", 1) => Some(Self::FileErrorFunction("file.format_error/1")),
            ("File", "cwd!", 0) => Some(Self::FileErrorFunction("File.cwd!/0")),
            ("File", "read!", 1) => Some(Self::FileErrorFunction("File.read!/1")),
            ("File", "read!", 2) => Some(Self::FileErrorFunction("File.read!/2")),
            ("File", "ls!", 0) => Some(Self::FileErrorFunction("File.ls!/0")),
            ("File", "ls!", 1) => Some(Self::FileErrorFunction("File.ls!/1")),
            ("File", "mkdir", 1) => Some(Self::FileErrorFunction("File.mkdir/1")),
            ("File", "mkdir!", 1) => Some(Self::FileErrorFunction("File.mkdir!/1")),
            ("File", "rmdir", 1) => Some(Self::FileErrorFunction("File.rmdir/1")),
            ("File", "rmdir!", 1) => Some(Self::FileErrorFunction("File.rmdir!/1")),
            ("File", "rm", 1) => Some(Self::FileErrorFunction("File.rm/1")),
            ("File", "rm!", 1) => Some(Self::FileErrorFunction("File.rm!/1")),
            ("File", "write", 2) => Some(Self::FileErrorFunction("File.write/2")),
            ("File", "write", 3) => Some(Self::FileErrorFunction("File.write/3")),
            ("File", "write!", 2) => Some(Self::FileErrorFunction("File.write!/2")),
            ("File", "write!", 3) => Some(Self::FileErrorFunction("File.write!/3")),
            ("File", "copy", 2) => Some(Self::FileErrorFunction("File.copy/2")),
            ("File", "copy", 3) => Some(Self::FileErrorFunction("File.copy/3")),
            ("File", "copy!", 2) => Some(Self::FileErrorFunction("File.copy!/2")),
            ("File", "copy!", 3) => Some(Self::FileErrorFunction("File.copy!/3")),
            ("file", "copy", arity @ (2 | 3)) => Some(Self::CopyFile(arity == 3)),
            ("File", "read_link", 1) => Some(Self::FileErrorFunction("File.read_link/1")),
            ("File", "read_link!", 1) => Some(Self::FileErrorFunction("File.read_link!/1")),
            ("File", "ln", 2) => Some(Self::FileErrorFunction("File.ln/2")),
            ("File", "ln!", 2) => Some(Self::FileErrorFunction("File.ln!/2")),
            ("File", "ln_s", 2) => Some(Self::FileErrorFunction("File.ln_s/2")),
            ("File", "ln_s!", 2) => Some(Self::FileErrorFunction("File.ln_s!/2")),
            ("file", "read_link", 1) => Some(Self::ReadFileLink),
            ("exnative_bif", "wildcard_file_names", 2) => Some(Self::WildcardFiles),
            ("filelib", "safe_relative_path", 2) => Some(Self::SafeRelativePath),
            ("File", "rename", 2) => Some(Self::FileErrorFunction("File.rename/2")),
            ("File", "rename!", 2) => Some(Self::FileErrorFunction("File.rename!/2")),
            ("file", "make_link", 2) => Some(Self::FilesystemPairOperation(
                FilesystemPairOperation::HardLink,
            )),
            ("file", "make_symlink", 2) => Some(Self::FilesystemPairOperation(
                FilesystemPairOperation::SymbolicLink,
            )),
            ("file", "rename", 2) => Some(Self::FilesystemPairOperation(
                FilesystemPairOperation::Rename,
            )),
            ("File", "cd", 1) => Some(Self::FileErrorFunction("File.cd/1")),
            ("File", "cd!", 1) => Some(Self::FileErrorFunction("File.cd!/1")),
            ("File", "cd!", 2) => Some(Self::FileErrorFunction("File.cd!/2")),
            ("File", "exists?", 1) => Some(Self::FileErrorFunction("File.exists?/1")),
            ("File", "exists?", 2) => Some(Self::FileErrorFunction("File.exists?/2")),
            ("File", "dir?", 1) => Some(Self::FileErrorFunction("File.dir?/1")),
            ("File", "dir?", 2) => Some(Self::FileErrorFunction("File.dir?/2")),
            ("File", "regular?", 1) => Some(Self::FileErrorFunction("File.regular?/1")),
            ("File", "regular?", 2) => Some(Self::FileErrorFunction("File.regular?/2")),
            ("elixir_utils", "read_file_type", arity @ (1 | 2)) => Some(Self::FileTypeInfo {
                follow: true,
                options: arity == 2,
            }),
            ("elixir_utils", "read_link_type", 1) => Some(Self::FileTypeInfo {
                follow: false,
                options: false,
            }),
            ("file", "write_file", arity @ (2 | 3)) => Some(Self::WriteFile(arity)),
            ("exnative_bif", "write_binary_file", 4) => Some(Self::WriteBinaryFile),
            (
                module @ ("file" | "exnative_bif"),
                function @ ("make_dir" | "del_dir" | "delete" | "delete_writable_file" | "set_cwd"),
                arity,
            ) => FilesystemMutation::resolve(module, function, arity).map(Self::FilesystemMutation),
            ("file", "list_dir", 1) => Some(Self::ListDirectory {
                public: false,
                with_path: true,
            }),
            ("File", "ls", arity @ (0 | 1)) => Some(Self::ListDirectory {
                public: true,
                with_path: arity == 1,
            }),
            ("file", "read_file", arity @ (1 | 2)) => Some(Self::ReadFile {
                public: false,
                options: arity == 2,
            }),
            ("File", "read", arity @ (1 | 2)) => Some(Self::ReadFile {
                public: true,
                options: arity == 2,
            }),
            ("System", "get_env", 1) => Some(Self::SystemEnv(SystemEnvOp::Get)),
            ("System", "get_env", 2) => Some(Self::SystemEnv(SystemEnvOp::GetDefault)),
            ("System", "fetch_env", 1) => Some(Self::SystemEnv(SystemEnvOp::Fetch)),
            ("String", "reverse", 1) => Some(Self::Grapheme(GraphemeOp::Reverse)),
            ("String", "codepoints", 1) => Some(Self::Grapheme(GraphemeOp::Codepoints)),
            ("String", "next_codepoint", 1) => Some(Self::Grapheme(GraphemeOp::NextCodepoint)),
            ("unicode_util", "cp", 1) => Some(Self::UnicodeCodepoint),
            ("unicode_util", "gc", 1) => Some(Self::UnicodeGrapheme),
            ("string", "length", 1) => Some(Self::ErlangStringLength),
            ("String", "length", 1) => Some(Self::Grapheme(GraphemeOp::Length)),
            ("exnative_bif", name @ ("path_absolute_name" | "filename_absolute_name"), 2) => {
                Some(Self::Filename {
                    operation: Filename::AbsoluteName {
                        public: name == "path_absolute_name",
                    },
                    path: false,
                })
            }
            (module @ ("Path" | "filename"), function, arity) => {
                let path = module == "Path";
                Filename::resolve(function, arity, path)
                    .map(|operation| Self::Filename { operation, path })
            }
            ("Kernel", "get_in", 2) => Some(Self::KernelPathFunction("Kernel.get_in/2")),
            ("Kernel", "put_in", 3) => Some(Self::KernelPathFunction("Kernel.put_in/3")),
            ("Kernel", "update_in", 3) => Some(Self::KernelPathFunction("Kernel.update_in/3")),
            ("Kernel", "get_and_update_in", 3) => {
                Some(Self::KernelPathFunction("Kernel.get_and_update_in/3"))
            }
            ("Access", "get_and_update", 3) => {
                Some(Self::AccessFunction("Access.get_and_update/3"))
            }
            ("String", "count", 2) => Some(Self::StringUnicodeFunction("String.count/2")),
            ("String", "bag_distance", 2) => {
                Some(Self::StringUnicodeFunction("String.bag_distance/2"))
            }
            ("String", "replace", 3) => Some(Self::StringReplace { options: false }),
            ("String", "replace", 4) => Some(Self::StringReplace { options: true }),
            ("String", "slice", 2) => Some(Self::StringUnicodeFunction("String.slice/2")),
            ("String", "splitter", 2) => Some(Self::StringSplitter { options: false }),
            ("String", "splitter", 3) => Some(Self::StringSplitter { options: true }),
            (
                "String",
                function @ ("valid?" | "valid_character?" | "replace_invalid" | "byte_slice"
                | "printable?" | "chunk"),
                arity,
            ) => StringUtf8Operation::resolve(function, arity).map(Self::StringUtf8),
            ("Registry", name, arity) => Self::registry_function(name, arity),
            ("String", "equivalent?", 2) => {
                Some(Self::StringUnicodeFunction("String.equivalent?/2"))
            }
            ("String", "normalize", 2) => Some(Self::StringUnicodeFunction("String.normalize/2")),
            ("unicode", function, 1) => unicode_normalization::Form::for_erlang(function)
                .map(Self::UnicodeNormalization)
                .or_else(|| UnicodeConversion::resolve(function, 1).map(Self::UnicodeConversion)),
            ("unicode", function, arity @ (2 | 3)) => {
                UnicodeConversion::resolve(function, arity).map(Self::UnicodeConversion)
            }
            ("binary", "compile_pattern", 1) => Some(Self::CompileBinaryPattern),
            ("exnative_bif", "binary_pattern_needles", 2) => Some(Self::BinaryPatternNeedles),
            ("exnative_bif", name, arity)
                if let Some(kind) = BinaryMatchKind::named(name, arity) =>
            {
                Some(Self::BinaryMatch(kind))
            }
            ("String", "graphemes", 1) => Some(Self::Grapheme(GraphemeOp::Split)),
            ("String", "myers_difference", 2) => Some(Self::StringMyersDifference),
            ("string", "titlecase", 1) => Some(Self::UnicodeTitlecase),
            ("exnative_bif", "file_info", 3) => Some(Self::FileInfo),
            ("file", "read_file_info", 1) => Some(Self::FileInfoFunction("file.read_file_info/1")),
            ("file", "read_file_info", 2) => Some(Self::FileInfoFunction("file.read_file_info/2")),
            ("file", "read_link_info", 1) => Some(Self::FileInfoFunction("file.read_link_info/1")),
            ("file", "read_link_info", 2) => Some(Self::FileInfoFunction("file.read_link_info/2")),
            ("File", "stat", 1) => Some(Self::FileInfoFunction("File.stat/1")),
            ("File", "stat", 2) => Some(Self::FileInfoFunction("File.stat/2")),
            ("File", "stat!", 1) => Some(Self::FileInfoFunction("File.stat!/1")),
            ("File", "stat!", 2) => Some(Self::FileInfoFunction("File.stat!/2")),
            ("File", "lstat", 1) => Some(Self::FileInfoFunction("File.lstat/1")),
            ("File", "lstat", 2) => Some(Self::FileInfoFunction("File.lstat/2")),
            ("File", "lstat!", 1) => Some(Self::FileInfoFunction("File.lstat!/1")),
            ("File", "lstat!", 2) => Some(Self::FileInfoFunction("File.lstat!/2")),
            ("File.Stat", "from_record", 1) => {
                Some(Self::FileInfoFunction("File.Stat.from_record/1"))
            }
            ("File.Stat", "to_record", 1) => Some(Self::FileInfoFunction("File.Stat.to_record/1")),
            ("erlang", "posixtime_to_universaltime", 1) => {
                Some(Self::PosixCalendar(PosixCalendar::ToUtc))
            }
            ("erlang", "universaltime_to_posixtime", 1) => {
                Some(Self::PosixCalendar(PosixCalendar::FromUtc))
            }
            ("erlang", "universaltime_to_localtime", 1) => {
                Some(Self::PosixCalendar(PosixCalendar::ToLocal))
            }
            ("erlang", "universaltime", 0) => {
                Some(Self::CalendarUnixFunction("erlang.universaltime/0"))
            }
            ("calendar", "universal_time", 0) => {
                Some(Self::CalendarUnixFunction("calendar.universal_time/0"))
            }
            ("calendar", "system_time_to_universal_time", 2) => Some(Self::CalendarUnixFunction(
                "calendar.system_time_to_universal_time/2",
            )),
            ("calendar", "system_time_to_local_time", 2) => Some(Self::CalendarUnixFunction(
                "calendar.system_time_to_local_time/2",
            )),
            ("Calendar.ISO", "from_unix", 2) => {
                Some(Self::CalendarUnixFunction("Calendar.ISO.from_unix/2"))
            }
            ("String", "jaro_distance", 2) => Some(Self::JaroSimilarity { public: true }),
            ("string", "jaro_similarity", 2) => Some(Self::JaroSimilarity { public: false }),
            ("String", "first", 1) => Some(Self::Grapheme(GraphemeOp::First)),
            ("String", "last", 1) => Some(Self::Grapheme(GraphemeOp::Last)),
            ("String", "next_grapheme", 1) => Some(Self::Grapheme(GraphemeOp::Next)),
            ("String", "next_grapheme_size", 1) => Some(Self::Grapheme(GraphemeOp::NextSize)),
            ("String", "at", 2) => Some(Self::GraphemeRange(GraphemeRange::At)),
            ("String", "split_at", 2) => Some(Self::GraphemeRange(GraphemeRange::SplitAt)),
            ("String", "slice", 3) => Some(Self::GraphemeRange(GraphemeRange::Slice)),
            ("Regex", "match?", 2) => Some(Self::Regex(RegexCall::RegexFirst)),
            ("Regex", "source", 1) => Some(Self::RegexField { options: false }),
            ("Regex", "opts", 1) => Some(Self::RegexField { options: true }),
            ("Regex", "names", 1) => Some(Self::RegexNames),
            ("Regex", "re_pattern", 1) => Some(Self::RegexPattern),
            ("Regex", "version", 0) => Some(Self::RegexVersion { elixir: true }),
            ("re", "inspect", 2) => Some(Self::RegexInspect),
            ("re", "run", arity @ (2 | 3)) => Some(Self::RegexRawRun {
                options: arity == 3,
            }),
            ("re", "import", 1) => Some(Self::RegexImport),
            ("ExNative.Regex", "jit!", 1) => Some(Self::RegexJit),
            ("ExNative.Regex", "jit", 1) => Some(Self::RegexTryJit),
            ("ExNative.Regex", "match?", 2) => Some(Self::Regex(RegexCall::JitMatch)),
            ("ExNative.Regex", "run", 2) => Some(Self::Regex(RegexCall::JitRun)),
            ("exnative_bif", "regex_loaded", 1) => Some(Self::RegexLoaded),
            ("re", "version", 0) => Some(Self::RegexVersion { elixir: false }),
            ("Regex", "escape", 1) => Some(Self::RegexEscape),
            ("Regex", "run", 2) => Some(Self::Regex(RegexCall::Run)),
            ("Regex", "replace", 3) => Some(Self::RegexReplace { options: false }),
            ("Regex", "replace", 4) => Some(Self::RegexReplace { options: true }),
            ("Regex", "run", 3) => Some(Self::Regex(RegexCall::RunOptions)),
            ("Regex", "scan", 2) => Some(Self::Regex(RegexCall::Scan)),
            ("Regex", "scan", 3) => Some(Self::Regex(RegexCall::ScanOptions)),
            ("Regex", "named_captures", 2) => Some(Self::Regex(RegexCall::Named)),
            ("Regex", "named_captures", 3) => Some(Self::Regex(RegexCall::NamedOptions)),
            ("Regex", name @ ("compile" | "compile!"), arity @ (1 | 2)) => {
                Some(Self::CompileRegex {
                    raising: name == "compile!",
                    options: arity == 2,
                    erlang: false,
                })
            }
            ("re", "compile", arity @ (1 | 2)) => Some(Self::CompileRegex {
                raising: false,
                options: arity == 2,
                erlang: true,
            }),
            ("String", "match?", 2) => Some(Self::Regex(RegexCall::StringFirst)),
            ("String", "split", 1) => Some(Self::SplitWords),
            ("String", "starts_with?", 2) => Some(Self::StringMatch(StringMatch::StartsWith)),
            ("String", "ends_with?", 2) => Some(Self::StringMatch(StringMatch::EndsWith)),
            ("String", "contains?", 2) => Some(Self::StringMatch(StringMatch::Contains)),
            ("String", "replace_prefix", 3) => Some(Self::ReplacePrefix),
            (module @ ("Regex" | "String"), "split", arity @ (2 | 3)) => Some(Self::SplitPattern {
                options: arity == 3,
                regex_first: module == "Regex",
            }),
            ("exnative_bif", "otp_upper", 1) => Some(Self::StringCase {
                transform: StringCaseTransform::OtpUpper,
                has_mode: false,
            }),
            ("exnative_bif", "otp_lower", 1) => Some(Self::StringCase {
                transform: StringCaseTransform::OtpLower,
                has_mode: false,
            }),
            ("exnative_bif", "otp_fold", 1) => Some(Self::StringCase {
                transform: StringCaseTransform::OtpFold,
                has_mode: false,
            }),
            ("String", "upcase", arity @ (1 | 2)) => Some(Self::StringCase {
                transform: StringCaseTransform::Upper,
                has_mode: arity == 2,
            }),
            ("String", "downcase", arity @ (1 | 2)) => Some(Self::StringCase {
                transform: StringCaseTransform::Lower,
                has_mode: arity == 2,
            }),
            ("String", "capitalize", arity @ (1 | 2)) => Some(Self::StringCase {
                transform: StringCaseTransform::Capitalize,
                has_mode: arity == 2,
            }),
            ("String", "trim", 1) => Some(Self::TrimWhitespace(TrimOp::Both)),
            ("String", "trim_leading", 1) => Some(Self::TrimWhitespace(TrimOp::Leading)),
            ("String", "trim_trailing", 1) => Some(Self::TrimWhitespace(TrimOp::Trailing)),
            ("String", "trim", 2) => Some(Self::TrimPattern(TrimOp::Both)),
            ("String", "trim_leading", 2) => Some(Self::TrimPattern(TrimOp::Leading)),
            ("String", "trim_trailing", 2) => Some(Self::TrimPattern(TrimOp::Trailing)),
            ("lists", "map", 2) => Some(Self::Iterate(Iteration::ListMap)),
            ("lists", "keymap", 3) => Some(Self::ListKeyMap),
            ("Enum", "map", 2) => Some(Self::Iterate(Iteration::EnumMap)),
            ("Enum", "map_join", 3) => Some(Self::Iterate(Iteration::EnumMapJoin)),
            ("Enum", "flat_map", 2) => Some(Self::Iterate(Iteration::EnumFlatMap)),
            ("Enum", "each", 2) => Some(Self::Iterate(Iteration::EnumEach)),
            ("Enum", "filter", 2) => Some(Self::Iterate(Iteration::EnumFilter)),
            ("Map", "new", 2) => Some(Self::Iterate(Iteration::MapNew)),
            ("lists", "member", 2) => Some(Self::ListMember),
            ("List", "myers_difference", 2) => Some(Self::ListMyers { nested: false }),
            ("List", "myers_difference", 3) => Some(Self::ListMyers { nested: true }),
            ("List", "keysort", 3) => Some(Self::ListKeySort),
            ("List", "wrap", 1) => Some(Self::ListWrap),
            ("List", "to_tuple", 1) | ("erlang", "list_to_tuple", 1) => Some(Self::ListToTuple),
            ("exnative_bif", width, 1) if width.starts_with("tuple_width_") => width
                .strip_prefix("tuple_width_")?
                .parse()
                .ok()
                .map(Self::ListToTupleWidth),
            ("List", "improper?", 1) => Some(Self::ListImproper),
            ("Enum", "dedup", 1) => Some(Self::ListDedup),
            ("Enum", "find_index", 2) => Some(Self::ListPredicate(ListPredicate::FindIndex)),
            ("Enum", "split_with", 2) => Some(Self::ListPredicate(ListPredicate::SplitWith)),
            ("Enum", "reduce", 3) => Some(Self::EnumReduce),
            ("Enum", "all?", 1) => Some(Self::EnumFromSource("Enum.all?/1")),
            ("Enum", "all?", 2) => Some(Self::EnumFromSource("Enum.all?/2")),
            ("Enum", "any?", 1) => Some(Self::EnumFromSource("Enum.any?/1")),
            ("Enum", "any?", 2) => Some(Self::EnumFromSource("Enum.any?/2")),
            ("Enum", "count", 2) => Some(Self::EnumFromSource("Enum.count/2")),
            ("Enum", "count_until", 2) => Some(Self::EnumFromSource("Enum.count_until/2")),
            ("Enum", "count_until", 3) => Some(Self::EnumFromSource("Enum.count_until/3")),
            ("Enum", "drop_while", 2) => Some(Self::EnumFromSource("Enum.drop_while/2")),
            ("Enum", "empty?", 1) => Some(Self::EnumFromSource("Enum.empty?/1")),
            ("Enum", "find", 2) => Some(Self::EnumFromSource("Enum.find/2")),
            ("Enum", "find", 3) => Some(Self::EnumFromSource("Enum.find/3")),
            ("Enum", "find_value", 2) => Some(Self::EnumFromSource("Enum.find_value/2")),
            ("Enum", "find_value", 3) => Some(Self::EnumFromSource("Enum.find_value/3")),
            ("Enum", "member?", 2) => Some(Self::EnumFromSource("Enum.member?/2")),
            // `value in list`, if the list is not a literal.
            ("Enum", "__in__", 2) => Some(Self::EnumFromSource("Enum.__in__/2")),
            ("Enum", "product", 1) => Some(Self::EnumFromSource("Enum.product/1")),
            ("Enum", "product_by", 2) => Some(Self::EnumFromSource("Enum.product_by/2")),
            ("Enum", "reduce_while", 3) => Some(Self::EnumFromSource("Enum.reduce_while/3")),
            ("Enum", "reject", 2) => Some(Self::EnumFromSource("Enum.reject/2")),
            ("Enum", "sum_by", 2) => Some(Self::EnumFromSource("Enum.sum_by/2")),
            ("Enum", "take_while", 2) => Some(Self::EnumFromSource("Enum.take_while/2")),
            ("Enum", "concat", 1) => Some(Self::EnumFinite("Enum.concat/1")),
            ("Enum", "concat", 2) => Some(Self::EnumFinite("Enum.concat/2")),
            ("Enum", "dedup_by", 2) => Some(Self::EnumFinite("Enum.dedup_by/2")),
            ("Enum", "drop", 2) => Some(Self::EnumFinite("Enum.drop/2")),
            ("Enum", "flat_map_reduce", 3) => Some(Self::EnumFinite("Enum.flat_map_reduce/3")),
            ("Enum", "reduce", 2) => Some(Self::EnumFinite("Enum.reduce/2")),
            ("Enum", "drop_every", 2) => Some(Self::EnumFinite("Enum.drop_every/2")),
            ("Enum", "intersperse", 2) => Some(Self::EnumFinite("Enum.intersperse/2")),
            ("Enum", "map_every", 3) => Some(Self::EnumFinite("Enum.map_every/3")),
            ("Enum", "map_intersperse", 3) => Some(Self::EnumFinite("Enum.map_intersperse/3")),
            ("Enum", "map_join", 2) => Some(Self::EnumFinite("Enum.map_join/2")),
            ("Enum", "map_reduce", 3) => Some(Self::EnumFinite("Enum.map_reduce/3")),
            ("Enum", "reverse", 2) => Some(Self::EnumFinite("Enum.reverse/2")),
            ("Enum", "scan", 2) => Some(Self::EnumFinite("Enum.scan/2")),
            ("Enum", "scan", 3) => Some(Self::EnumFinite("Enum.scan/3")),
            ("Enum", "split_while", 2) => Some(Self::EnumFinite("Enum.split_while/2")),
            ("Enum", "take_every", 2) => Some(Self::EnumFinite("Enum.take_every/2")),
            ("Enum", "unzip", 1) => Some(Self::EnumFinite("Enum.unzip/1")),
            ("Enum", "with_index", 1) => Some(Self::EnumFinite("Enum.with_index/1")),
            ("Enum", "with_index", 2) => Some(Self::EnumFinite("Enum.with_index/2")),
            ("Enum", "frequencies", 1) => Some(Self::EnumOrdering("Enum.frequencies/1")),
            ("Enum", "frequencies_by", 2) => Some(Self::EnumOrdering("Enum.frequencies_by/2")),
            ("Enum", "group_by", 2) => Some(Self::EnumOrdering("Enum.group_by/2")),
            ("Enum", "group_by", 3) => Some(Self::EnumOrdering("Enum.group_by/3")),
            ("Enum", "sort", 2) => Some(Self::EnumOrdering("Enum.sort/2")),
            ("Enum", "sort_by", 2) => Some(Self::EnumOrdering("Enum.sort_by/2")),
            ("Enum", "sort_by", 3) => Some(Self::EnumOrdering("Enum.sort_by/3")),
            ("Enum", "uniq_by", 2) => Some(Self::EnumOrdering("Enum.uniq_by/2")),
            ("Enum", "at", 2) => Some(Self::EnumIndexing("Enum.at/2")),
            ("Enum", "at", 3) => Some(Self::EnumIndexing("Enum.at/3")),
            ("Enum", "fetch!", 2) => Some(Self::EnumIndexing("Enum.fetch!/2")),
            ("Enum", "slice", 2) => Some(Self::EnumIndexing("Enum.slice/2")),
            ("Enum", "slice", 3) => Some(Self::EnumIndexing("Enum.slice/3")),
            ("Enum", "split", 2) => Some(Self::EnumIndexing("Enum.split/2")),
            ("Enum", "reverse_slice", 3) => Some(Self::EnumIndexing("Enum.reverse_slice/3")),
            ("Enum", "slide", 3) => Some(Self::EnumIndexing("Enum.slide/3")),
            ("Enum", "random", 1) => Some(Self::EnumFinite("Enum.random/1")),
            ("Enum", "take_random", 2) => Some(Self::EnumFinite("Enum.take_random/2")),
            ("Enum", "into", 2) => Some(Self::CollectionInto("Enum.into/2")),
            ("Enum", "into", 3) => Some(Self::CollectionInto("Enum.into/3")),
            ("Stream", "into", 2) => Some(Self::CollectionInto("Stream.into/2")),
            ("Stream", "into", 3) => Some(Self::CollectionInto("Stream.into/3")),
            ("Enum", "zip_with", 2) => Some(Self::CollectionZip("Enum.zip_with/2")),
            ("Enum", "zip_reduce", 3) => Some(Self::CollectionZip("Enum.zip_reduce/3")),
            ("List", "zip", 1) => Some(Self::CollectionZip("List.zip/1")),
            ("Enum", "zip", 1) => Some(Self::CollectionZip("Enum.zip/1")),
            ("Stream", "zip", 1) => Some(Self::CollectionZip("Stream.zip/1")),
            ("Stream", "zip_with", 2) => Some(Self::CollectionZip("Stream.zip_with/2")),
            ("Enum", "chunk_while", 4) => Some(Self::CollectionChunk("Enum.chunk_while/4")),
            ("Enum", "chunk_by", 2) => Some(Self::CollectionChunk("Enum.chunk_by/2")),
            ("Enum", "chunk_every", 2) => Some(Self::CollectionChunk("Enum.chunk_every/2")),
            ("Enum", "chunk_every", 3) => Some(Self::CollectionChunk("Enum.chunk_every/3")),
            ("Enum", "chunk_every", 4) => Some(Self::CollectionChunk("Enum.chunk_every/4")),
            ("Stream", "chunk_while", 4) => Some(Self::CollectionChunk("Stream.chunk_while/4")),
            ("Stream", "chunk_by", 2) => Some(Self::CollectionChunk("Stream.chunk_by/2")),
            ("Stream", "chunk_every", 2) => Some(Self::CollectionChunk("Stream.chunk_every/2")),
            ("Stream", "chunk_every", 3) => Some(Self::CollectionChunk("Stream.chunk_every/3")),
            ("Stream", "chunk_every", 4) => Some(Self::CollectionChunk("Stream.chunk_every/4")),
            ("Stream", "zip", 2) => Some(Self::CollectionZip("Stream.zip/2")),
            ("Stream", "zip_with", 3) => Some(Self::CollectionZip("Stream.zip_with/3")),
            ("Enum", "zip", 2) => Some(Self::CollectionZip("Enum.zip/2")),
            ("Enum", "zip_with", 3) => Some(Self::CollectionZip("Enum.zip_with/3")),
            ("Enum", "zip_reduce", 4) => Some(Self::CollectionZip("Enum.zip_reduce/4")),
            ("MapSet", "new", 0) => Some(Self::MapSetFromSource("MapSet.new/0")),
            ("MapSet", "new", 1) => Some(Self::MapSetFromSource("MapSet.new/1")),
            ("MapSet", "to_list", 1) => Some(Self::MapSetFromSource("MapSet.to_list/1")),
            ("erlang" | "Kernel", "hd", 1) => Some(Self::ListAccess(ListAccess::Head)),
            ("erlang" | "Kernel", "tl", 1) => Some(Self::ListAccess(ListAccess::Tail)),
            ("String.Chars", "to_string", 1) => Some(Self::StringChars),
            ("List.Chars", "to_charlist", 1) => Some(Self::ListChars),
            ("exnative_bif", "string_chars_if_defined", 1) => Some(Self::OptionalStringChars),
            ("exnative_bif", "atom_spelling", 2) => Some(Self::AtomSpelling),
            ("exnative_bif", "mfa_text", 3) => Some(Self::MfaText),
            ("Atom", "to_string", 1) | ("erlang", "atom_to_binary", 1) => Some(Self::AtomToBinary),
            ("Atom", "to_charlist", 1) | ("erlang", "atom_to_list", 1) => {
                Some(Self::AtomToCharlist)
            }
            ("Float", "parse", 1) => Some(Self::FloatParse),
            ("erlang" | "Kernel", "round", 1) => Some(Self::Round),
            ("Float", "to_string", 1) => Some(Self::FloatToString { erlang: false }),
            ("erlang", "float_to_binary", 2) => Some(Self::FloatToString { erlang: true }),
            ("erlang", "float_to_binary", 1) => Some(Self::FloatScientific { list: false }),
            ("erlang", "float_to_list", 1) => Some(Self::FloatScientific { list: true }),
            ("Kernel", "=~", 2) => Some(Self::Regex(RegexCall::Operator)),
            ("List", "to_string", 1) => Some(Self::ListToString),
            ("List", "to_charlist", 1) => Some(Self::ListToCharlist),
            ("erlang", "and", 2) => Some(Self::StrictBoolean(StrictBoolean::And)),
            ("erlang", "or", 2) => Some(Self::StrictBoolean(StrictBoolean::Or)),
            ("erlang", "xor", 2) => Some(Self::StrictBoolean(StrictBoolean::Xor)),
            ("erlang", "andalso", 2) => Some(Self::ShortBoolean(BooleanOp::And)),
            ("erlang", "orelse", 2) => Some(Self::ShortBoolean(BooleanOp::Or)),
            ("erlang", "not", 1) => Some(Self::BooleanNot),
            ("erlang", "error", 1) => Some(Self::ErlangError),
            ("erlang", "error", 2) => Some(Self::ErlangErrorArgs),
            ("erlang", "raise", 3) => Some(Self::ErlangReraise),
            ("ArgumentError", "exception", 1) => Some(Self::MessageException(RaiseKind::Argument)),
            ("RuntimeError", "exception", 1) => Some(Self::MessageException(RaiseKind::Runtime)),
            ("Kernel.Utils", "raise", 1) => Some(Self::NormalizeRaise),
            ("UnicodeConversionError", "exception", 1) => Some(Self::UnicodeConversionException),
            ("erlang", "fun_info", 2) => Some(Self::FunctionInfo { elixir: false }),
            ("Function", "identity", 1) => Some(Self::FunctionIdentity),
            ("Function", "info", 2) => Some(Self::FunctionInfo { elixir: true }),
            ("erlang", "fun_info_mfa", 1) => Some(Self::FunctionMfa),
            ("Code", "ensure_loaded", 1) => Some(Self::EnsureModule {
                api: "Code.ensure_loaded/1",
                predicate: false,
            }),
            ("Code", "ensure_compiled", 1) => Some(Self::EnsureModule {
                api: "Code.ensure_compiled/1",
                predicate: false,
            }),
            ("Code", "ensure_loaded?", 1) => Some(Self::EnsureModule {
                api: "Code.ensure_loaded?/1",
                predicate: true,
            }),
            ("Code", "ensure_compiled?", 1) => Some(Self::EnsureModule {
                api: "Code.ensure_compiled?/1",
                predicate: true,
            }),
            ("erlang", "function_exported", 3) | ("Kernel", "function_exported?", 3) => {
                Some(Self::FunctionExported)
            }
            ("erlang", "make_fun", 3) => Some(Self::FunctionCapture { elixir: false }),
            ("Function", "capture", 3) => Some(Self::FunctionCapture { elixir: true }),
            ("erlang" | "Kernel", "is_function", 2) => Some(Self::HasFunctionArity),
            ("erlang" | "Kernel", "apply", 2) => Some(Self::FunctionApply),
            ("erlang" | "Kernel", "apply", 3) => Some(Self::MfaApply),
            ("exnative_bif", "calendar_wall_period", 3) => {
                Some(Self::CalendarCallback(calendar::Callback::WallPeriod))
            }
            ("exnative_bif", "calendar_utc_period", 3) => {
                Some(Self::CalendarCallback(calendar::Callback::UtcPeriod))
            }
            ("exnative_bif", "calendar_day_rollover", 1) => {
                Some(Self::CalendarCallback(calendar::Callback::DayRollover))
            }
            ("exnative_bif", "calendar_to_iso_days", 8) => {
                Some(Self::CalendarCallback(calendar::Callback::ToIsoDays))
            }
            ("exnative_bif", "calendar_from_iso_days", 2) => {
                Some(Self::CalendarCallback(calendar::Callback::FromIsoDays))
            }
            ("exnative_bif", "calendar_datetime_to_string", 12) => {
                Some(Self::CalendarCallback(calendar::Callback::FormatDateTime))
            }
            ("exnative_bif", "calendar_naive_datetime_to_string", 8) => Some(
                Self::CalendarCallback(calendar::Callback::FormatNaiveDateTime),
            ),
            ("exnative_bif", "calendar_time_to_day_fraction", 5) => {
                Some(Self::CalendarCallback(calendar::Callback::ClockToFraction))
            }
            ("exnative_bif", "calendar_time_from_day_fraction", 2) => Some(Self::CalendarCallback(
                calendar::Callback::ClockFromFraction,
            )),
            ("exnative_bif", "calendar_iso_days_to_beginning_of_day", 2) => {
                Some(Self::CalendarCallback(calendar::Callback::BeginningOfDay))
            }
            ("exnative_bif", "calendar_iso_days_to_end_of_day", 2) => {
                Some(Self::CalendarCallback(calendar::Callback::EndOfDay))
            }
            ("exnative_bif", "calendar_valid_date", 4) => {
                Some(Self::CalendarCallback(calendar::Callback::ValidDate))
            }
            ("exnative_bif", "calendar_valid_time", 5) => {
                Some(Self::CalendarCallback(calendar::Callback::ValidTime))
            }
            ("exnative_bif", "calendar_shift_date", 5) => {
                Some(Self::CalendarCallback(calendar::Callback::ShiftDate))
            }
            ("exnative_bif", "calendar_shift_time", 6) => {
                Some(Self::CalendarCallback(calendar::Callback::ShiftTime))
            }
            ("exnative_bif", "calendar_shift_naive_datetime", 9) => Some(Self::CalendarCallback(
                calendar::Callback::ShiftNaiveDateTime,
            )),
            ("exnative_bif", "calendar_date_to_string", 4) => {
                Some(Self::CalendarCallback(calendar::Callback::FormatDate))
            }
            ("exnative_bif", "calendar_time_to_string", 5) => {
                Some(Self::CalendarCallback(calendar::Callback::FormatTime))
            }
            ("exnative_bif", "calendar_day_of_week", 5) => {
                Some(Self::CalendarCallback(calendar::Callback::DayOfWeek))
            }
            ("exnative_bif", "calendar_day_of_year", 4) => {
                Some(Self::CalendarCallback(calendar::Callback::DayOfYear))
            }
            ("exnative_bif", "calendar_quarter_of_year", 4) => {
                Some(Self::CalendarCallback(calendar::Callback::QuarterOfYear))
            }
            ("exnative_bif", "calendar_year_of_era", 4) => {
                Some(Self::CalendarCallback(calendar::Callback::YearOfEra))
            }
            ("exnative_bif", "calendar_day_of_era", 4) => {
                Some(Self::CalendarCallback(calendar::Callback::DayOfEra))
            }
            ("exnative_bif", "calendar_days_in_month", 3) => {
                Some(Self::CalendarCallback(calendar::Callback::DaysInMonth))
            }
            ("exnative_bif", "calendar_months_in_year", 2) => {
                Some(Self::CalendarCallback(calendar::Callback::MonthsInYear))
            }
            ("exnative_bif", "calendar_leap_year", 2) => {
                Some(Self::CalendarCallback(calendar::Callback::LeapYear))
            }
            ("erlang", "binary_to_list", 1) => {
                Some(Self::BinaryFunction("erlang.binary_to_list/1"))
            }
            ("erlang", "binary_to_list", 3) => {
                Some(Self::BinaryFunction("erlang.binary_to_list/3"))
            }
            ("erlang" | "Kernel", "throw", 1) => Some(Self::Transfer(TransferKind::Throw)),
            ("erlang" | "Kernel", "exit", 1) => Some(Self::Transfer(TransferKind::Exit)),
            ("Integer", "parse", arity @ (1 | 2)) => Some(Self::ParseIntegerPrefix {
                explicit: arity == 2,
            }),
            ("String", "to_integer", 1) | ("erlang", "binary_to_integer", 1) => {
                Some(Self::ParseInteger)
            }
            ("String", "to_integer", 2) | ("erlang", "binary_to_integer", 2) => {
                Some(Self::ParseIntegerRadix)
            }
            ("List", "to_integer", arity @ (1 | 2))
            | ("erlang", "list_to_integer", arity @ (1 | 2)) => Some(Self::ParseIntegerChars {
                explicit: arity == 2,
            }),
            ("erlang", "binary_to_float", 1) => {
                Some(Self::StrictFloat(StrictFloatOperation::Binary))
            }
            ("String", "to_float", 1) => Some(Self::StrictFloat(StrictFloatOperation::String)),
            ("erlang", "list_to_float", 1) => {
                Some(Self::StrictFloat(StrictFloatOperation::Charlist))
            }
            ("List", "to_float", 1) => Some(Self::StrictFloat(StrictFloatOperation::List)),
            ("List", "to_atom", 1) | ("erlang", "list_to_atom", 1) => {
                Some(Self::ParseAtomChars { existing: false })
            }
            ("List", "to_existing_atom", 1) | ("erlang", "list_to_existing_atom", 1) => {
                Some(Self::ParseAtomChars { existing: true })
            }
            (
                module @ ("String" | "erlang"),
                name @ ("to_atom"
                | "to_existing_atom"
                | "binary_to_atom"
                | "binary_to_existing_atom"),
                arity,
            ) => BinaryAtomOperation::resolve(module, name, arity).map(Self::BinaryAtom),
            ("erlang", "monotonic_time", 0) => Some(Self::ClockTime {
                clock: Clock::Monotonic,
                unit: false,
            }),
            ("erlang", "monotonic_time", 1) => Some(Self::ClockTime {
                clock: Clock::Monotonic,
                unit: true,
            }),
            ("erlang", "system_time", 0) => Some(Self::ClockTime {
                clock: Clock::System,
                unit: false,
            }),
            ("erlang", "system_time", 1) => Some(Self::ClockTime {
                clock: Clock::System,
                unit: true,
            }),
            ("erlang", "time_offset", arity @ (0 | 1)) => Some(Self::ClockTime {
                clock: Clock::Offset,
                unit: arity == 1,
            }),
            ("System", "time_offset", 0) => Some(Self::ClockTime {
                clock: Clock::Offset,
                unit: false,
            }),
            ("os", "system_time", arity @ (0 | 1)) => Some(Self::ClockTime {
                clock: Clock::OperatingSystem,
                unit: arity == 1,
            }),
            ("System", "os_time", 0) => Some(Self::ClockTime {
                clock: Clock::OperatingSystem,
                unit: false,
            }),
            ("erlang", "convert_time_unit", 3) => Some(Self::ConvertTimeUnit),
            ("System", "convert_time_unit", 3) => {
                Some(Self::SystemTime(time_units::SystemTime::Convert))
            }
            ("System", "monotonic_time", 1) => {
                Some(Self::SystemTime(time_units::SystemTime::Monotonic))
            }
            ("System", "system_time", 1) => Some(Self::SystemTime(time_units::SystemTime::System)),
            ("System", "os_time", 1) => Some(Self::SystemTime(time_units::SystemTime::Os)),
            ("System", "time_offset", 1) => Some(Self::SystemTime(time_units::SystemTime::Offset)),
            ("exnative_bif", "deprecated_time_unit", 2) => Some(Self::DeprecatedTimeUnit),
            ("erlang", "phash2", 1 | 2) => Some(Self::PortableTermHash(id.arity == 2)),
            ("exnative_bif", "registry_lock_identity", 1) => Some(Self::RegistryLockIdentity),
            (module @ ("erlang" | "System" | "os"), name, arity)
                if SystemInfoQuery::resolve(module, name, arity).is_some() =>
            {
                SystemInfoQuery::resolve(module, name, arity).map(Self::SystemInfo)
            }
            ("erlang" | "System", "unique_integer", 0 | 1) => {
                Some(Self::UniqueInteger(id.arity == 1))
            }
            ("Integer", "to_string", 1) | ("erlang", "integer_to_binary", 1) => {
                Some(Self::FormatInteger)
            }
            ("Integer", "to_string", 2) | ("erlang", "integer_to_binary", 2) => {
                Some(Self::FormatIntegerRadix)
            }
            ("Integer", "to_charlist", 1) | ("erlang", "integer_to_list", 1) => {
                Some(Self::FormatIntegerCharlist)
            }
            ("Integer", "to_charlist", 2) | ("erlang", "integer_to_list", 2) => {
                Some(Self::FormatIntegerCharlistRadix)
            }
            ("erlang" | "Kernel", "+", 1) => Some(Self::IntegerUnary(Unary::Plus)),
            ("erlang" | "Kernel", "-", 1) => Some(Self::IntegerUnary(Unary::Negate)),
            ("erlang" | "Kernel", "abs", 1) => Some(Self::IntegerUnary(Unary::Abs)),
            ("erlang" | "Bitwise", "bnot", 1) => Some(Self::IntegerUnary(Unary::BitNot)),
            ("erlang" | "Kernel", "+", 2) => Some(Self::IntegerBinary(BinaryOp::Add)),
            ("erlang" | "Kernel", "-", 2) => Some(Self::IntegerBinary(BinaryOp::Subtract)),
            ("erlang" | "Kernel", "*", 2) => Some(Self::IntegerBinary(BinaryOp::Multiply)),
            ("erlang" | "Kernel", "/", 2) => Some(Self::FloatBinary(FloatOp::Divide)),
            ("erlang" | "Kernel", "div", 2) => Some(Self::IntegerBinary(BinaryOp::Divide)),
            ("erlang" | "Kernel", "rem", 2) => Some(Self::IntegerBinary(BinaryOp::Remainder)),
            ("Integer", "floor_div", 2) => Some(Self::IntegerBinary(BinaryOp::FloorDivide)),
            ("Integer", "ceil_div", 2) => Some(Self::IntegerBinary(BinaryOp::CeilDivide)),
            ("Integer", "mod", 2) => Some(Self::IntegerBinary(BinaryOp::Modulo)),
            ("erlang" | "Bitwise", "band" | "&&&", 2) => {
                Some(Self::IntegerBinary(BinaryOp::BitAnd))
            }
            ("erlang" | "Bitwise", "bor" | "|||", 2) => Some(Self::IntegerBinary(BinaryOp::BitOr)),
            ("erlang" | "Bitwise", "bxor", 2) => Some(Self::IntegerBinary(BinaryOp::BitXor)),
            ("erlang" | "Bitwise", "bsl" | "<<<", 2) => {
                Some(Self::IntegerBinary(BinaryOp::ShiftLeft))
            }
            ("erlang" | "Bitwise", "bsr" | ">>>", 2) => {
                Some(Self::IntegerBinary(BinaryOp::ShiftRight))
            }
            ("Map", "get", 2) => Some(Self::MapGet),
            ("Map", "get", 3) => Some(Self::MapGetDefault),
            ("maps", "get", 2) => Some(Self::MapGetRequired { erlang: false }),
            ("maps", "update", 3) => Some(Self::MapReplace {
                preserve_struct_tag: false,
            }),
            ("exnative_bif", "update_struct_field", 3) => Some(Self::MapReplace {
                preserve_struct_tag: true,
            }),
            ("exnative_bif", "replace_present_key", 3) => Some(Self::MapReplacePresent),
            ("exnative_bif", "validate_struct_result", 2) => Some(Self::ValidateStructResult),
            ("erlang", "map_get", 2) => Some(Self::MapGetRequired { erlang: true }),
            ("Map", "fetch!", 2) => Some(Self::MapFetchRequired),
            ("maps", "get", 3) => Some(Self::MapGetDefaultRaw),
            ("Access", "get", 2) => Some(Self::AccessGet { default: false }),
            ("Access", "get", 3) => Some(Self::AccessGet { default: true }),
            ("Keyword", "get", 2) => Some(Self::KeywordGet { default: false }),
            ("Keyword", "get", 3) => Some(Self::KeywordGet { default: true }),
            ("Map", "fetch", 2) => Some(Self::MapFetch { key_first: false }),
            ("maps", "find", 2) => Some(Self::MapFetch { key_first: true }),
            ("Map", "put", 3) => Some(Self::MapPut { map_first: true }),
            ("maps", "put", 3) => Some(Self::MapPut { map_first: false }),
            ("Map", "has_key?", 2) => Some(Self::MapHasKey(MapKeyCall::Map)),
            ("Kernel", "is_map_key", 2) => Some(Self::MapHasKey(MapKeyCall::Kernel)),
            ("erlang", "is_map_key", 2) => Some(Self::MapHasKey(MapKeyCall::Erlang)),
            ("maps", "is_key", 2) => Some(Self::MapHasKey(MapKeyCall::ErlangMaps)),
            ("maps", "from_list", 1) => Some(Self::MapsFromList),
            ("erts_internal", "cmp_term", 2) => Some(Self::MapKeyOrder),
            ("maps", name, arity) if MapsOperation::resolve(name, arity).is_some() => {
                MapsOperation::resolve(name, arity).map(Self::Maps)
            }
            ("erlang" | "Kernel", "map_size", 1) => Some(Self::MapSize),
            ("erlang" | "Kernel", "length", 1) => Some(Self::ListLength),
            ("List", "first", 1) => Some(Self::ListEndpoint(ListEnd::First, ListFallback::Nil)),
            ("List", "first", 2) => Some(Self::ListEndpoint(ListEnd::First, ListFallback::Default)),
            ("List", "first!", 1) => Some(Self::ListEndpoint(ListEnd::First, ListFallback::Raise)),
            ("List", "last", 1) => Some(Self::ListEndpoint(ListEnd::Last, ListFallback::Nil)),
            ("List", "last", 2) => Some(Self::ListEndpoint(ListEnd::Last, ListFallback::Default)),
            ("List", "last!", 1) => Some(Self::ListEndpoint(ListEnd::Last, ListFallback::Raise)),
            ("erlang" | "Kernel", "++", 2) => Some(Self::ListAppend),
            ("erlang" | "Kernel", "--", 2) => Some(Self::ListSubtract),
            ("List", "flatten", 1) => Some(Self::ListFlatten { tail: false }),
            ("List", "flatten", 2) => Some(Self::ListFlatten { tail: true }),
            ("List", "duplicate", 2) => Some(Self::ListDuplicate),
            ("Enum", "reverse", 1) => Some(Self::ListSequence(ListOperation::Reverse)),
            ("Enum", "sum", 1) => Some(Self::ListSequence(ListOperation::Sum)),
            ("Enum", "count", 1) => Some(Self::ListSequence(ListOperation::Count)),
            ("Enum", "to_list", 1) => Some(Self::ListSequence(ListOperation::ToList)),
            ("Enum", "sort", 1) => Some(Self::ListSequence(ListOperation::Sort)),
            ("Enum", "uniq", 1) => Some(Self::ListSequence(ListOperation::Uniq)),
            ("Enum", "max", 1) => Some(Self::ListSequence(ListOperation::Max)),
            ("Enum", "max", 2) => Some(Self::EnumExtrema("Enum.max/2")),
            ("Enum", "max", 3) => Some(Self::EnumExtrema("Enum.max/3")),
            ("Enum", "min", 1) => Some(Self::ListSequence(ListOperation::Min)),
            ("Enum", "min", 2) => Some(Self::EnumExtrema("Enum.min/2")),
            ("Enum", "min", 3) => Some(Self::EnumExtrema("Enum.min/3")),
            ("Enum", "max_by", 2) => Some(Self::EnumExtrema("Enum.max_by/2")),
            ("Enum", "max_by", 3) => Some(Self::EnumExtrema("Enum.max_by/3")),
            ("Enum", "max_by", 4) => Some(Self::EnumExtrema("Enum.max_by/4")),
            ("Enum", "min_by", 2) => Some(Self::EnumExtrema("Enum.min_by/2")),
            ("Enum", "min_by", 3) => Some(Self::EnumExtrema("Enum.min_by/3")),
            ("Enum", "min_by", 4) => Some(Self::EnumExtrema("Enum.min_by/4")),
            ("Enum", "min_max", 1) => Some(Self::EnumExtrema("Enum.min_max/1")),
            ("Enum", "min_max", 2) => Some(Self::EnumExtrema("Enum.min_max/2")),
            ("Enum", "min_max", 3) => Some(Self::EnumExtrema("Enum.min_max/3")),
            ("Enum", "min_max_by", 2) => Some(Self::EnumExtrema("Enum.min_max_by/2")),
            ("Enum", "min_max_by", 3) => Some(Self::EnumExtrema("Enum.min_max_by/3")),
            ("Enum", "min_max_by", 4) => Some(Self::EnumExtrema("Enum.min_max_by/4")),
            ("Enum", "take", 2) => Some(Self::ListSequence(ListOperation::Take)),
            ("Enum", "fetch", 2) => Some(Self::ListSequence(ListOperation::Fetch)),
            ("Stream", "iterate", 2) => Some(Self::StreamIterate),
            ("Stream", "unfold", 2) => Some(Self::StreamUnfold),
            ("Stream", "resource", 3) => Some(Self::StreamResource),
            ("Stream", "cycle", 1) => Some(Self::StreamCycleTimers("Stream.cycle/1")),
            ("Stream", "interval", 1) => Some(Self::StreamCycleTimers("Stream.interval/1")),
            ("Stream", "timer", 1) => Some(Self::StreamCycleTimers("Stream.timer/1")),
            ("Stream", "map", 2) => Some(Self::StreamTransform(stream::Stage::Map)),
            ("Stream", "each", 2) => Some(Self::StreamTransform(stream::Stage::Each)),
            ("Stream", "dedup", 1) => Some(Self::StreamTransform(stream::Stage::Dedup)),
            ("Stream", "dedup_by", 2) => Some(Self::StreamTransform(stream::Stage::DedupBy)),
            ("Stream", "uniq", 1) => Some(Self::StreamTransform(stream::Stage::Uniq)),
            ("Stream", "uniq_by", 2) => Some(Self::StreamTransform(stream::Stage::UniqBy)),
            ("Stream", "filter", 2) => Some(Self::StreamTransform(stream::Stage::Filter)),
            ("Stream", "reject", 2) => Some(Self::StreamTransform(stream::Stage::Reject)),
            ("Stream", "drop", 2) => Some(Self::StreamTransform(stream::Stage::Drop)),
            ("Stream", "drop_every", 2) => Some(Self::StreamTransform(stream::Stage::DropEvery)),
            ("Stream", "drop_while", 2) => Some(Self::StreamTransform(stream::Stage::DropWhile)),
            ("Stream", "take", 2) => Some(Self::StreamTake),
            ("Stream", "duplicate", 2) => Some(Self::StreamFromSource("Stream.duplicate/2")),
            ("Stream", "from_index", 0) => Some(Self::StreamFromSource("Stream.from_index/0")),
            ("Stream", "from_index", 1) => Some(Self::StreamFromSource("Stream.from_index/1")),
            ("Stream", "repeatedly", 1) => Some(Self::StreamFromSource("Stream.repeatedly/1")),
            ("Stream", "run", 1) => Some(Self::StreamFromSource("Stream.run/1")),
            ("Stream", "transform", 3) => Some(Self::StreamComposition("Stream.transform/3")),
            ("Stream", "transform", 4) => Some(Self::StreamComposition("Stream.transform/4")),
            ("Stream", "transform", 5) => Some(Self::StreamComposition("Stream.transform/5")),
            ("Stream", "flat_map", 2) => Some(Self::StreamComposition("Stream.flat_map/2")),
            ("Stream", "concat", 1) => Some(Self::StreamComposition("Stream.concat/1")),
            ("Stream", "concat", 2) => Some(Self::StreamComposition("Stream.concat/2")),
            ("Stream", "intersperse", 2) => Some(Self::StreamComposition("Stream.intersperse/2")),
            ("Stream", "take_while", 2) => Some(Self::StreamTransform(stream::Stage::TakeWhile)),
            ("Stream", "take_every", 2) => Some(Self::StreamTransform(stream::Stage::TakeEvery)),
            ("Stream", "map_every", 3) => Some(Self::StreamTransform(stream::Stage::MapEvery)),
            ("Stream", "scan", 2 | 3) => Some(Self::StreamTransform(stream::Stage::Scan {
                initial: id.arity == 3,
            })),
            ("Stream", "with_index", arity @ (1 | 2)) => {
                Some(Self::StreamTransform(stream::Stage::WithIndex {
                    default: arity == 1,
                }))
            }
            ("exnative_bif", "stream_take_forward", 2) => {
                Some(Self::StreamTransform(stream::Stage::Take))
            }
            ("exnative_bif", "stream_delegated", 1) => {
                Some(Self::StreamTransform(stream::Stage::Delegated))
            }
            ("binary", "copy", 1) => Some(Self::BinaryCopyOnce),
            ("String", "duplicate", 2) | ("binary", "copy", 2) => Some(Self::BinaryCopy),
            ("binary", function, arity) => {
                binary_functions::resolve(function, arity).map(Self::BinaryFunction)
            }
            ("erlang" | "Kernel", "tuple_size", 1) => Some(Self::TupleSize),
            ("Kernel", "elem", 2) => Some(Self::TupleElement),
            ("erlang", "setelement", 3) => Some(Self::TupleSetElement { zero_based: false }),
            ("Kernel", "put_elem", 3) => Some(Self::TupleSetElement { zero_based: true }),
            ("erlang", "element", 2) => Some(Self::ErlangElement),
            // The intrinsic that Erlang definitions of built-in functions use
            // to report argument errors (frontend/stdlib).
            ("exnative_bif", "argument_error", 1) => Some(Self::BifArgumentError),
            ("exnative_bif", "empty_enumeration", 1) => Some(Self::BifEmptyEnumeration),
            ("exnative_bif", "inspect_enumerable", 1) => Some(Self::BifInspectEnumerable),
            ("exnative_bif", "keysort_first", 2) => Some(Self::BifKeysortFirst),
            ("exnative_bif", "map_update", 4) => Some(Self::BifMapUpdate),
            ("exnative_bif", "map_update_path", 4) => Some(Self::BifMapPathUpdate),
            ("exnative_bif", "on_error", 2) => Some(Self::BifOnError),
            ("Collectable", "into", 1) => Some(Self::CollectableInto),
            ("exnative_bif", "collectable_open", 1) => Some(Self::BifCollectableOpen),
            ("exnative_bif", "collectable_prepend", 2) => Some(Self::BifCollectablePrepend),
            ("exnative_bif", "enumerable_function_reduce", 6) => {
                Some(Self::EnumerableFunctionReduce)
            }
            ("exnative_bif", "enumerable_count", 3) => {
                Some(Self::Enumerable(enumerable::Callback::Count))
            }
            ("exnative_bif", "enumerable_member", 4) => {
                Some(Self::Enumerable(enumerable::Callback::Member))
            }
            ("exnative_bif", "enumerable_reduce", 6) => {
                Some(Self::Enumerable(enumerable::Callback::Reduce))
            }
            ("exnative_bif", "enumerable_slice", 3) => {
                Some(Self::Enumerable(enumerable::Callback::Slice))
            }
            ("erlang" | "Kernel", "bit_size", 1) => Some(Self::BitSize),
            ("erlang" | "Kernel", "byte_size", 1) => Some(Self::ByteSize),
            ("erlang" | "Kernel", "binary_part", 3) => Some(Self::BinaryPart),
            ("erlang", "binary_part", 2) => Some(Self::BinaryPartPair),
            ("erlang" | "Kernel", name, 1) => {
                TypePredicate::from_call(name).map(Self::TypePredicate)
            }
            ("erlang" | "Kernel", name, 2) => Comparison::from_call(name).map(Self::Compare),
            _ => None,
        }
    }

    fn specialize(self, args: &[TypedExpr]) -> Self {
        if self == Self::Regex(RegexCall::Operator)
            && args.iter().all(|argument| argument.ty.is_binary())
        {
            return Self::BinaryContains;
        }
        if !args.iter().any(|arg| arg.ty.is_float()) {
            return self;
        }
        match self {
            Self::IntegerUnary(op @ (Unary::Plus | Unary::Negate | Unary::Abs)) => {
                Self::FloatUnary(op)
            }
            Self::IntegerBinary(BinaryOp::Add) => Self::FloatBinary(FloatOp::Add),
            Self::IntegerBinary(BinaryOp::Subtract) => Self::FloatBinary(FloatOp::Subtract),
            Self::IntegerBinary(BinaryOp::Multiply) => Self::FloatBinary(FloatOp::Multiply),
            _ => self,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Puts { device: false } => "IO.puts/1",
            Self::Puts { device: true } => "IO.puts/2",
            Self::StandardFileWrite => "file.write/2",
            Self::FileHandle(operation) => operation.name(),
            Self::PublicFileOpen { arity, bang } => match (arity, bang) {
                (1, false) => "File.open/1",
                (2, false) => "File.open/2",
                (3, false) => "File.open/3",
                (1, true) => "File.open!/1",
                (2, true) => "File.open!/2",
                (3, true) => "File.open!/3",
                _ => unreachable!("public File.open arity"),
            },
            Self::StdioIsTerminal => "exnative_bif.stdio_is_terminal/1",
            Self::StandardInput {
                count: false,
                latin1: false,
            } => "ExNative.Native.StandardInput.read_line/1",
            Self::StandardInput {
                count: true,
                latin1: false,
            } => "ExNative.Native.StandardInput.read_chars/2",
            Self::StandardInput {
                count: false,
                latin1: true,
            } => "ExNative.Native.StandardInput.read_binary_line/1",
            Self::StandardInput {
                count: true,
                latin1: true,
            } => "ExNative.Native.StandardInput.read_binary_chars/2",
            Self::WriteChars { host: true, .. } => "exnative_bif.host_put_chars/2",
            Self::WriteChars {
                device,
                string_chars,
                ..
            } => match (device, string_chars) {
                (false, true) => "IO.write/1",
                (true, true) => "IO.write/2",
                (false, false) => "io.put_chars/1",
                (true, false) => "io.put_chars/2",
            },
            Self::IoInspect { options: false } => "IO.inspect/1",
            Self::IoInspect { options: true } => "IO.inspect/2",
            Self::IoInspectDevice => "IO.inspect/3",
            Self::Inspect { options: false } => "Kernel.inspect/1",
            Self::Inspect { options: true } => "Kernel.inspect/2",
            Self::InspectConcat => "Inspect.Algebra.concat/2",
            Self::InspectBreak { separator: false } => "Inspect.Algebra.break/0",
            Self::InspectBreak { separator: true } => "Inspect.Algebra.break/1",
            Self::InspectGroup => "Inspect.Algebra.group/1",
            Self::InspectNest {
                explicit_mode: false,
            } => "Inspect.Algebra.nest/2",
            Self::InspectNest {
                explicit_mode: true,
            } => "Inspect.Algebra.nest/3",
            Self::ExceptionMessage => "Exception.message/1",
            Self::StringToCharlist => "String.to_charlist/1",
            Self::OsGetenv(false) => "os.getenv/1",
            Self::OsGetenv(true) => "os.getenv/2",
            Self::OsEnvironmentList(false) => "os.getenv/0",
            Self::OsEnvironmentList(true) => "os.env/0",
            Self::SystemEnvironmentList => "System.get_env/0",
            Self::OsFindExecutable(false) => "os.find_executable/1",
            Self::OsFindExecutable(true) => "os.find_executable/2",
            Self::SystemFindExecutable => "System.find_executable/1",
            Self::WorkingDirectory(false) => "file.get_cwd/0",
            Self::WorkingDirectory(true) => "File.cwd/0",
            Self::HomeDirectory(query) => query.name(),
            Self::ReadFile {
                public: false,
                options: false,
            } => "file.read_file/1",
            Self::ReadFile {
                public: false,
                options: true,
            } => "file.read_file/2",
            Self::ReadFile {
                public: true,
                options: false,
            } => "File.read/1",
            Self::ReadFile {
                public: true,
                options: true,
            } => "File.read/2",
            Self::SystemEnv(SystemEnvOp::Get) => "System.get_env/1",
            Self::SystemEnv(SystemEnvOp::GetDefault) => "System.get_env/2",
            Self::SystemEnv(SystemEnvOp::Fetch) => "System.fetch_env/1",
            Self::Grapheme(operation) => operation.name(),
            Self::UnicodeCodepoint => "unicode_util.cp/1",
            Self::UnicodeGrapheme => "unicode_util.gc/1",
            Self::ErlangStringLength => "string.length/1",
            Self::BinaryFunction(label) => label,
            Self::Filename { operation, path } => operation.name(path),
            Self::Ets(operation) => operation.name(),
            Self::GlobalName(op) => op.name(),
            Self::AccessFunction(label) => label,
            Self::KernelPathFunction(label) => label,
            Self::StringUnicodeFunction(label) => label,
            Self::StringUtf8(operation) => operation.name(),
            Self::StringSplitter { options: false } => "String.splitter/2",
            Self::StringSplitter { options: true } => "String.splitter/3",
            Self::StringReplace { options: false } => "String.replace/3",
            Self::StringReplace { options: true } => "String.replace/4",
            Self::RegistryFunction(label) => label,
            Self::CompileBinaryPattern => "binary.compile_pattern/1",
            Self::BinaryPatternNeedles => "exnative_bif.binary_pattern_needles/2",
            Self::BinaryMatch(kind) => kind.name(),
            Self::UnicodeNormalization(form) => form.name(),
            Self::UnicodeConversion(conversion) => conversion.name(),
            Self::StringMyersDifference => "String.myers_difference/2",
            Self::UnicodeTitlecase => "string.titlecase/1",
            Self::PosixCalendar(PosixCalendar::ToUtc) => "erlang.posixtime_to_universaltime/1",
            Self::PosixCalendar(PosixCalendar::FromUtc) => "erlang.universaltime_to_posixtime/1",
            Self::PosixCalendar(PosixCalendar::ToLocal) => "erlang.universaltime_to_localtime/1",
            Self::CalendarUnixFunction(label) => label,
            Self::FileInfo => "exnative_bif.file_info/3",
            Self::FileInfoFunction(label) => label,
            Self::JaroSimilarity { public: true } => "String.jaro_distance/2",
            Self::JaroSimilarity { public: false } => "string.jaro_similarity/2",
            Self::GraphemeRange(operation) => operation.name(),
            Self::Regex(RegexCall::RegexFirst) => "Regex.match?/2",
            Self::RegexField { options: false } => "Regex.source/1",
            Self::RegexField { options: true } => "Regex.opts/1",
            Self::RegexNames => "Regex.names/1",
            Self::RegexPattern => "Regex.re_pattern/1",
            Self::RegexInspect => "re.inspect/2",
            Self::RegexRawRun { options: false } => "re.run/2",
            Self::RegexRawRun { options: true } => "re.run/3",
            Self::RegexImport => "re.import/1",
            Self::RegexJit => "ExNative.Regex.jit!/1",
            Self::RegexTryJit => "ExNative.Regex.jit/1",
            Self::Regex(RegexCall::JitMatch) => "ExNative.Regex.match?/2",
            Self::Regex(RegexCall::JitRun) => "ExNative.Regex.run/2",
            Self::RegexLoaded => "exnative_bif.regex_loaded/1",
            Self::RegexVersion { elixir: true } => "Regex.version/0",
            Self::RegexVersion { elixir: false } => "re.version/0",
            Self::RegexEscape => "Regex.escape/1",
            Self::Regex(RegexCall::Run) => "Regex.run/2",
            Self::RegexReplace { options: false } => "Regex.replace/3",
            Self::RegexReplace { options: true } => "Regex.replace/4",
            Self::Regex(RegexCall::RunOptions) => "Regex.run/3",
            Self::Regex(RegexCall::Scan) => "Regex.scan/2",
            Self::Regex(RegexCall::ScanOptions) => "Regex.scan/3",
            Self::Regex(RegexCall::Named) => "Regex.named_captures/2",
            Self::Regex(RegexCall::NamedOptions) => "Regex.named_captures/3",
            Self::CompileRegex {
                erlang: true,
                options: false,
                ..
            } => "re.compile/1",
            Self::CompileRegex {
                erlang: true,
                options: true,
                ..
            } => "re.compile/2",
            Self::CompileRegex {
                raising,
                options,
                erlang: false,
            } => match (raising, options) {
                (false, false) => "Regex.compile/1",
                (false, true) => "Regex.compile/2",
                (true, false) => "Regex.compile!/1",
                (true, true) => "Regex.compile!/2",
            },
            Self::StringChars => "String.Chars.to_string/1",
            Self::ListChars => "List.Chars.to_charlist/1",
            Self::OptionalStringChars => "exnative_bif.string_chars_if_defined/1",
            Self::AtomSpelling => "exnative_bif.atom_spelling/2",
            Self::MfaText => "exnative_bif.mfa_text/3",
            Self::AtomToBinary => "erlang.atom_to_binary/1",
            Self::AtomToCharlist => "erlang.atom_to_list/1",
            Self::FloatParse => "Float.parse/1",
            Self::Round => "Kernel.round/1",
            Self::FloatToString { erlang: false } => "Float.to_string/1",
            Self::FloatToString { erlang: true } => "erlang.float_to_binary/2",
            Self::FloatScientific { list: false } => "erlang.float_to_binary/1",
            Self::FloatScientific { list: true } => "erlang.float_to_list/1",
            Self::SplitWords => "String.split/1",
            Self::StringMatch(StringMatch::StartsWith) => "String.starts_with?/2",
            Self::StringMatch(StringMatch::EndsWith) => "String.ends_with?/2",
            Self::StringMatch(StringMatch::Contains) => "String.contains?/2",
            Self::ReplacePrefix => "String.replace_prefix/3",
            Self::SplitPattern {
                options: false,
                regex_first: false,
            } => "String.split/2",
            Self::SplitPattern {
                options: true,
                regex_first: false,
            } => "String.split/3",
            Self::SplitPattern {
                options: false,
                regex_first: true,
            } => "Regex.split/2",
            Self::SplitPattern {
                options: true,
                regex_first: true,
            } => "Regex.split/3",
            Self::StringCase {
                transform,
                has_mode,
            } => match (transform, has_mode) {
                (StringCaseTransform::OtpUpper, _) => "exnative_bif.otp_upper/1",
                (StringCaseTransform::OtpLower, _) => "exnative_bif.otp_lower/1",
                (StringCaseTransform::OtpFold, _) => "exnative_bif.otp_fold/1",
                (StringCaseTransform::Upper, false) => "String.upcase/1",
                (StringCaseTransform::Upper, true) => "String.upcase/2",
                (StringCaseTransform::Lower, false) => "String.downcase/1",
                (StringCaseTransform::Lower, true) => "String.downcase/2",
                (StringCaseTransform::Capitalize, false) => "String.capitalize/1",
                (StringCaseTransform::Capitalize, true) => "String.capitalize/2",
            },
            Self::TrimWhitespace(operation) => match operation {
                TrimOp::Both => "String.trim/1",
                TrimOp::Leading => "String.trim_leading/1",
                TrimOp::Trailing => "String.trim_trailing/1",
            },
            Self::TrimPattern(operation) => match operation {
                TrimOp::Both => "String.trim/2",
                TrimOp::Leading => "String.trim_leading/2",
                TrimOp::Trailing => "String.trim_trailing/2",
            },
            Self::Iterate(Iteration::ListMap) => "lists.map/2",
            Self::Iterate(Iteration::ListKeyMap(_)) | Self::ListKeyMap => "lists.keymap/3",
            Self::Iterate(Iteration::EnumMap) => "Enum.map/2",
            Self::Iterate(Iteration::EnumMapJoin) => "Enum.map_join/3",
            Self::Iterate(Iteration::EnumFlatMap) => "Enum.flat_map/2",
            Self::Iterate(Iteration::EnumEach) => "Enum.each/2",
            Self::Iterate(Iteration::EnumFilter) => "Enum.filter/2",
            Self::Iterate(Iteration::MapNew) => "Map.new/2",
            Self::EnumReduce => "Enum.reduce/3",
            Self::EnumFromSource(label)
            | Self::EnumFinite(label)
            | Self::EnumOrdering(label)
            | Self::EnumIndexing(label)
            | Self::EnumExtrema(label)
            | Self::StreamCycleTimers(label) => label,
            Self::MapSetFromSource(label) => label,
            Self::CollectionChunk(label)
            | Self::CollectionInto(label)
            | Self::CollectionZip(label) => label,
            Self::ListAccess(ListAccess::Head) => "Kernel.hd/1",
            Self::ListAccess(ListAccess::Tail) => "Kernel.tl/1",
            Self::Regex(RegexCall::StringFirst) => "String.match?/2",
            Self::Regex(RegexCall::Operator) | Self::BinaryContains => "Kernel.=~/2",
            Self::ListToString => "List.to_string/1",
            Self::ListToCharlist => "List.to_charlist/1",
            Self::BooleanNot => "Kernel.not/1",
            Self::ErlangError => "erlang.error/1",
            Self::ErlangErrorArgs => "erlang.error/2",
            Self::ErlangReraise => "erlang.raise/3",
            Self::MessageException(RaiseKind::Argument) => "ArgumentError.exception/1",
            Self::MessageException(RaiseKind::Runtime | RaiseKind::ExplicitRuntime) => {
                "RuntimeError.exception/1"
            }
            Self::NormalizeRaise => "Kernel.Utils.raise/1",
            Self::UnicodeConversionException => "UnicodeConversionError.exception/1",
            Self::FunctionInfo { elixir: false } => "erlang.fun_info/2",
            Self::FunctionIdentity => "Function.identity/1",
            Self::FunctionInfo { elixir: true } => "Function.info/2",
            Self::FunctionMfa => "erlang.fun_info_mfa/1",
            Self::FunctionExported => "erlang.function_exported/3",
            Self::EnsureModule { api, .. } => api,
            Self::FunctionCapture { elixir: false } => "erlang.make_fun/3",
            Self::FunctionCapture { elixir: true } => "Function.capture/3",
            Self::HasFunctionArity => "Kernel.is_function/2",
            Self::FunctionApply => "Kernel.apply/2",
            Self::MfaApply => "erlang.apply/3",
            Self::CalendarCallback(callback) => callback.adapter_name(),
            Self::ListPredicate(ListPredicate::FindIndex) => "Enum.find_index/2",
            Self::ListMember => "lists.member/2",
            Self::ListMyers { nested: false } => "List.myers_difference/2",
            Self::ListMyers { nested: true } => "List.myers_difference/3",
            Self::ListKeySort => "List.keysort/3",
            Self::ListWrap => "List.wrap/1",
            Self::ListToTuple => "List.to_tuple/1",
            Self::ListToTupleWidth(_) => "exnative_bif.tuple_width/1",
            Self::ListImproper => "List.improper?/1",
            Self::ListDedup => "Enum.dedup/1",
            Self::ListPredicate(ListPredicate::SplitWith) => "Enum.split_with/2",
            Self::Transfer(TransferKind::Throw) => "Kernel.throw/1",
            Self::Transfer(TransferKind::Exit) => "Kernel.exit/1",
            Self::Argv => "System.argv/0",
            Self::ApplicationStart {
                arity,
                call,
                erlang,
            } => call.name(arity, erlang),
            Self::ApplicationStop { erlang: false } => "Application.stop/1",
            Self::ApplicationStop { erlang: true } => "application.stop/1",
            Self::ApplicationEnv(op) => op.name(),
            Self::ApplicationMetadata(query) => query.name(),
            Self::Dictionary(op) => op.name(),
            Self::PersistentTerm(op) => op.name(),
            Self::LoggerPrimary(op) => op.name(),
            Self::CaughtStackPrefix => "exnative_bif.caught_stack_prefix/2",
            Self::EtfServe(EtfPayload::Int64) => "ExNative.ETF.serve_int64/1",
            Self::EtfServe(EtfPayload::Integer) => "ExNative.ETF.serve_integer/1",
            Self::EtfServe(EtfPayload::Binary) => "ExNative.ETF.serve_binary/1",
            Self::EtfServe(EtfPayload::Atom) => "ExNative.ETF.serve_atom/2",
            Self::EtfServe(EtfPayload::Term) => "ExNative.ETF.serve_term/2",
            Self::Random(RandomOp::LegacySeed) => "random.seed/1",
            Self::Random(RandomOp::LegacyUniform) => "random.uniform/1",
            Self::Random(RandomOp::Seed) => "rand.seed/2",
            Self::Random(RandomOp::Uniform) => "rand.uniform/0",
            Self::Random(RandomOp::Bounded) => "rand.uniform/1",
            Self::Random(RandomOp::Shuffle) => "Enum.shuffle/1",
            Self::Extremum { max: true } => "Kernel.max/2",
            Self::Extremum { max: false } => "Kernel.min/2",
            Self::ForeignCall => "ExNative.FFI.call/2",
            Self::ForeignSharedCall => "ExNative.FFI.call_shared/3",
            Self::ForeignWithHandle => "ExNative.FFI.with_handle/4",
            Self::ActorSelf => "erlang.self/0",
            Self::ActorYield => "erlang.yield/0",
            Self::TlsProviderReady => "exnative_bif.tls_provider_ready/0",
            Self::ActorGroupLeader { kernel: false } => "erlang.group_leader/0",
            Self::ActorGroupLeader { kernel: true } => "exnative_bif.kernel_group_leader/0",
            Self::IoInputDevice => "exnative_bif.io_input_device/1",
            Self::IoScanCallback => "exnative_bif.io_scan_callback/3",
            Self::IoScanDispatch => "exnative_bif.io_scan_dispatch/4",
            Self::ActorSetGroupLeader { elixir: false } => "erlang.group_leader/2",
            Self::ActorSetGroupLeader { elixir: true } => "Process.group_leader/2",
            Self::Node { argument: false } => "erlang.node/0",
            Self::Node { argument: true } => "erlang.node/1",
            Self::Tcp(adapter) => adapter.name,
            Self::Udp(adapter) => adapter.name,
            Self::Inet(adapter) => adapter.name,
            Self::InetText(adapter) => adapter.name,
            Self::SocketOptions(adapter) => adapter.name,
            Self::InetFormatError => "inet.format_error/1",
            Self::HostName => "inet.gethostname/0",
            Self::SendFile(name) => name,
            Self::SendFileTo(source) => source.name(),
            Self::DecodePacket => "erlang.decode_packet/3",
            Self::ActorMakeRef => "erlang.make_ref/0",
            Self::ActorIdentityText(ActorIdentityKind::Pid) => "erlang.pid_to_list/1",
            Self::ActorIdentityText(ActorIdentityKind::Reference) => "erlang.ref_to_list/1",
            Self::ActorAlias { options: false } => "erlang.alias/0",
            Self::ActorAlias { options: true } => "erlang.alias/1",
            Self::ActorUnalias => "erlang.unalias/1",
            Self::ActorAlive => "Process.alive?/1",
            Self::ActorRegister { direct: false } => "Process.register/2",
            Self::ActorRegister { direct: true } => "erlang.register/2",
            Self::ActorUnregister => "Process.unregister/1",
            Self::ActorWhereis { direct: false } => "Process.whereis/1",
            Self::ActorWhereis { direct: true } => "erlang.whereis/1",
            Self::ActorList {
                names: false,
                elixir: false,
            } => "erlang.processes/0",
            Self::ActorList {
                names: true,
                elixir: false,
            } => "erlang.registered/0",
            Self::ActorList {
                names: false,
                elixir: true,
            } => "Process.list/0",
            Self::ActorList {
                names: true,
                elixir: true,
            } => "Process.registered/0",
            Self::ActorInfo {
                elixir: false,
                defaults: true,
            } => "erlang.process_info/1",
            Self::ActorInfo {
                elixir: false,
                defaults: false,
            } => "erlang.process_info/2",
            Self::ActorInfo {
                elixir: true,
                defaults: true,
            } => "Process.info/1",
            Self::ActorInfo {
                elixir: true,
                defaults: false,
            } => "Process.info/2",
            Self::ActorMonitor {
                direct: false,
                options: false,
            } => "Process.monitor/1",
            Self::ActorMonitor {
                direct: false,
                options: true,
            } => "Process.monitor/2",
            Self::ActorMonitor {
                direct: true,
                options: false,
            } => "erlang.monitor/2",
            Self::ActorMonitor {
                direct: true,
                options: true,
            } => "erlang.monitor/3",
            Self::ActorDemonitor { options: false } => "Process.demonitor/1",
            Self::ActorDemonitor { options: true } => "erlang.demonitor/2",
            Self::ActorTimer(operation) => operation.name(),
            Self::ActorSpawn {
                options: true,
                mfa: false,
                ..
            } => "erlang.spawn_opt/2",
            Self::ActorSpawn {
                options: true,
                mfa: true,
                ..
            } => "erlang.spawn_opt/4",
            Self::ActorSpawn {
                mode,
                mfa,
                options: false,
            } => match (mode, mfa) {
                (ActorSpawnMode::Plain, false) => "erlang.spawn/1",
                (ActorSpawnMode::Plain, true) => "erlang.spawn/3",
                (ActorSpawnMode::Monitor, false) => "erlang.spawn_monitor/1",
                (ActorSpawnMode::Monitor, true) => "erlang.spawn_monitor/3",
                (ActorSpawnMode::Link, false) => "erlang.spawn_link/1",
                (ActorSpawnMode::Link, true) => "erlang.spawn_link/3",
            },
            Self::ActorLink { unlink: false } => "erlang.link/1",
            Self::ActorLink { unlink: true } => "erlang.unlink/1",
            Self::ActorHibernate => "erlang.hibernate/3",
            Self::ActorSaveCalls => "erlang.process_flag/3",
            Self::ActorTrapExit => "erlang.process_flag/2",
            Self::ActorExitSignal => "erlang.exit/2",
            Self::ActorSend { options: false } => "erlang.send/2",
            Self::ActorSend { options: true } => "erlang.send/3",
            Self::SupervisorStart {
                otp: false,
                three: false,
            } => "Supervisor.start_link/2",
            Self::SupervisorStart {
                otp: false,
                three: true,
            } => "Supervisor.start_link/3",
            Self::SupervisorStart {
                otp: true,
                three: false,
            } => "supervisor.start_link/2",
            Self::SupervisorStart {
                otp: true,
                three: true,
            } => "supervisor.start_link/3",
            Self::GenServer(op) => op.label,
            Self::Join { separator: false } => "Enum.join/1",
            Self::Join { separator: true } => "Enum.join/2",
            Self::IodataToBinary => "IO.iodata_to_binary/1",
            Self::IodataLength => "erlang.iolist_size/1",
            Self::ListToBinary => "erlang.list_to_binary/1",
            Self::IoChardataToString => "IO.chardata_to_string/1",
            Self::FileErrorFunction(label) => label,
            Self::FilesystemMutation(operation) => operation.name(),
            Self::WriteFile(2) => "file.write_file/2",
            Self::WriteFile(_) => "file.write_file/3",
            Self::WriteBinaryFile => "exnative_bif.write_binary_file/4",
            Self::CopyFile(false) => "file.copy/2",
            Self::CopyFile(true) => "file.copy/3",
            Self::FileTypeInfo {
                follow: true,
                options: false,
            } => "elixir_utils.read_file_type/1",
            Self::FileTypeInfo {
                follow: true,
                options: true,
            } => "elixir_utils.read_file_type/2",
            Self::FileTypeInfo { follow: false, .. } => "elixir_utils.read_link_type/1",
            Self::ReadFileLink => "file.read_link/1",
            Self::WildcardFiles => "exnative_bif.wildcard_file_names/2",
            Self::SafeRelativePath => "filelib.safe_relative_path/2",
            Self::FilesystemPairOperation(operation) => operation.name(),
            Self::ListDirectory { public: false, .. } => "file.list_dir/1",
            Self::ListDirectory {
                public: true,
                with_path: false,
            } => "File.ls/0",
            Self::ListDirectory {
                public: true,
                with_path: true,
            } => "File.ls/1",
            Self::RangeNew { step: false } => "Range.new/2",
            Self::RangeNew { step: true } => "Range.new/3",
            Self::ParseInteger => "String.to_integer/1",
            Self::ParseIntegerRadix => "String.to_integer/2",
            Self::ParseIntegerChars { explicit: false } => "List.to_integer/1",
            Self::ParseIntegerChars { explicit: true } => "List.to_integer/2",
            Self::StrictFloat(operation) => operation.name(),
            Self::ParseAtomChars { existing: false } => "List.to_atom/1",
            Self::ParseAtomChars { existing: true } => "List.to_existing_atom/1",
            Self::BinaryAtom(operation) => operation.name(),
            Self::ParseIntegerPrefix { explicit: false } => "Integer.parse/1",
            Self::ParseIntegerPrefix { explicit: true } => "Integer.parse/2",
            Self::FormatInteger => "Integer.to_string/1",
            Self::FormatIntegerRadix => "Integer.to_string/2",
            Self::ClockTime {
                clock: Clock::Monotonic,
                unit: false,
            } => "erlang.monotonic_time/0",
            Self::ClockTime {
                clock: Clock::Monotonic,
                unit: true,
            } => "erlang.monotonic_time/1",
            Self::ClockTime {
                clock: Clock::System,
                unit: false,
            } => "erlang.system_time/0",
            Self::ClockTime {
                clock: Clock::System,
                unit: true,
            } => "erlang.system_time/1",
            Self::ClockTime {
                clock: Clock::Offset,
                unit: false,
            } => "erlang.time_offset/0",
            Self::ClockTime {
                clock: Clock::Offset,
                unit: true,
            } => "erlang.time_offset/1",
            Self::ClockTime {
                clock: Clock::OperatingSystem,
                unit: false,
            } => "os.system_time/0",
            Self::ClockTime {
                clock: Clock::OperatingSystem,
                unit: true,
            } => "os.system_time/1",
            Self::ConvertTimeUnit => "erlang.convert_time_unit/3",
            Self::SystemTime(operation) => operation.adapter(),
            Self::DeprecatedTimeUnit => "exnative_bif.deprecated_time_unit/2",
            Self::SystemInfo(query) => query.name(),
            Self::LocalNodes(false) => "erlang.nodes/0",
            Self::LocalNodes(true) => "erlang.nodes/1",
            Self::NodeAlive => "erlang.is_alive/0",
            Self::PortableTermHash(false) => "erlang.phash2/1",
            Self::PortableTermHash(true) => "erlang.phash2/2",
            Self::RegistryLockIdentity => "exnative_bif.registry_lock_identity/1",
            Self::UniqueInteger(false) => "erlang.unique_integer/0",
            Self::UniqueInteger(true) => "erlang.unique_integer/1",
            Self::FormatIntegerCharlist => "Integer.to_charlist/1",
            Self::FormatIntegerCharlistRadix => "Integer.to_charlist/2",
            Self::IntegerUnary(Unary::Plus) => "Kernel.+/1",
            Self::IntegerUnary(Unary::Negate) => "Kernel.-/1",
            Self::IntegerUnary(Unary::Abs) => "Kernel.abs/1",
            Self::IntegerUnary(Unary::BitNot) => "Bitwise.bnot/1",
            Self::IntegerBinary(BinaryOp::Add) => "Kernel.+/2",
            Self::IntegerBinary(BinaryOp::Subtract) => "Kernel.-/2",
            Self::IntegerBinary(BinaryOp::Multiply) => "Kernel.*/2",
            Self::IntegerBinary(BinaryOp::Divide) => "Kernel.div/2",
            Self::IntegerBinary(BinaryOp::Remainder) => "Kernel.rem/2",
            Self::IntegerBinary(BinaryOp::FloorDivide) => "Integer.floor_div/2",
            Self::IntegerBinary(BinaryOp::CeilDivide) => "Integer.ceil_div/2",
            Self::IntegerBinary(BinaryOp::Modulo) => "Integer.mod/2",
            Self::IntegerBinary(BinaryOp::BitAnd) => "Bitwise.band/2",
            Self::IntegerBinary(BinaryOp::BitOr) => "Bitwise.bor/2",
            Self::IntegerBinary(BinaryOp::BitXor) => "Bitwise.bxor/2",
            Self::IntegerBinary(BinaryOp::ShiftLeft) => "Bitwise.bsl/2",
            Self::IntegerBinary(BinaryOp::ShiftRight) => "Bitwise.bsr/2",
            Self::FloatUnary(op) => Self::IntegerUnary(op).name(),
            Self::FloatBinary(FloatOp::Add) => "Kernel.+/2",
            Self::FloatBinary(FloatOp::Subtract) => "Kernel.-/2",
            Self::FloatBinary(FloatOp::Multiply) => "Kernel.*/2",
            Self::FloatBinary(FloatOp::Divide) => "Kernel.//2",
            Self::Math(function) => function.label(),
            Self::Compare(operation) => operation.name(),
            Self::TypePredicate(predicate) => predicate.name(),
            Self::StrictBoolean(StrictBoolean::And) => "erlang.and/2",
            Self::StrictBoolean(StrictBoolean::Or) => "erlang.or/2",
            Self::StrictBoolean(StrictBoolean::Xor) => "erlang.xor/2",
            Self::ShortBoolean(BooleanOp::And) => "erlang.andalso/2",
            Self::ShortBoolean(BooleanOp::Or) => "erlang.orelse/2",
            Self::MapGet => "Map.get/2",
            Self::MapGetDefault => "Map.get/3",
            Self::MapGetDefaultRaw => "maps.get/3",
            Self::MapGetRequired { erlang: false } => "maps.get/2",
            Self::MapGetRequired { erlang: true } => "erlang.map_get/2",
            Self::MapReplace {
                preserve_struct_tag: false,
            } => "maps.update/3",
            Self::MapReplace {
                preserve_struct_tag: true,
            } => "exnative_bif.update_struct_field/3",
            Self::MapReplacePresent => "exnative_bif.replace_present_key/3",
            Self::ValidateStructResult => "exnative_bif.validate_struct_result/2",
            Self::MapFetchRequired => "Map.fetch!/2",
            Self::AccessGet { default: false } => "Access.get/2",
            Self::AccessGet { default: true } => "Access.get/3",
            Self::KeywordGet { default: false } => "Keyword.get/2",
            Self::KeywordGet { default: true } => "Keyword.get/3",
            Self::MapFetch { key_first: false } => "Map.fetch/2",
            Self::MapFetch { key_first: true } => "maps.find/2",
            Self::MapPut { map_first: true } => "Map.put/3",
            Self::MapPut { map_first: false } => "maps.put/3",
            Self::MapHasKey(MapKeyCall::Map) => "Map.has_key?/2",
            Self::MapHasKey(MapKeyCall::Kernel) => "Kernel.is_map_key/2",
            Self::MapHasKey(MapKeyCall::Erlang) => "erlang.is_map_key/2",
            Self::MapHasKey(MapKeyCall::ErlangMaps) => "maps.is_key/2",
            Self::MapsFromList => "maps.from_list/1",
            Self::Maps(operation) => operation.name(),
            Self::MapKeyOrder => "erts_internal.cmp_term/2",
            Self::MapSize => "Kernel.map_size/1",
            Self::ListLength => "Kernel.length/1",
            Self::ListEndpoint(end, fallback) => match (end, fallback) {
                (ListEnd::First, ListFallback::Nil) => "List.first/1",
                (ListEnd::First, ListFallback::Default) => "List.first/2",
                (ListEnd::First, ListFallback::Raise) => "List.first!/1",
                (ListEnd::Last, ListFallback::Nil) => "List.last/1",
                (ListEnd::Last, ListFallback::Default) => "List.last/2",
                (ListEnd::Last, ListFallback::Raise) => "List.last!/1",
            },
            Self::ListAppend => "Kernel.++/2",
            Self::ListSubtract => "Kernel.--/2",
            Self::ListFlatten { tail: false } => "List.flatten/1",
            Self::ListFlatten { tail: true } => "List.flatten/2",
            Self::ListDuplicate => "List.duplicate/2",
            Self::ListSequence(ListOperation::Reverse) => "Enum.reverse/1",
            Self::ListSequence(ListOperation::Sum) => "Enum.sum/1",
            Self::ListSequence(ListOperation::Count) => "Enum.count/1",
            Self::ListSequence(ListOperation::ToList) => "Enum.to_list/1",
            Self::ListSequence(ListOperation::Sort) => "Enum.sort/1",
            Self::ListSequence(ListOperation::Uniq) => "Enum.uniq/1",
            Self::ListSequence(ListOperation::Min) => "Enum.min/1",
            Self::ListSequence(ListOperation::Max) => "Enum.max/1",
            Self::ListSequence(ListOperation::Take) => "Enum.take/2",
            Self::ListSequence(ListOperation::DropExact(_)) => "Enum.drop_exact/2",
            Self::ListSequence(ListOperation::Fetch) => "Enum.fetch/2",
            Self::StreamIterate => "Stream.iterate/2",
            Self::StreamUnfold => "Stream.unfold/2",
            Self::StreamResource => "Stream.resource/3",
            Self::StreamTake => "Stream.take/2",
            Self::StreamTransform(stage) => stage.label(),
            Self::StreamFromSource(label) | Self::StreamComposition(label) => label,
            Self::BinaryCopyOnce => "binary.copy/1",
            Self::BinaryCopy => "binary.copy/2",
            Self::TupleSize => "Kernel.tuple_size/1",
            Self::TupleElement => "Kernel.elem/2",
            Self::TupleSetElement { zero_based: false } => "erlang.setelement/3",
            Self::TupleSetElement { zero_based: true } => "Kernel.put_elem/3",
            Self::ErlangElement => "erlang.element/2",
            Self::BifArgumentError => "exnative_bif.argument_error/1",
            Self::BifEmptyEnumeration => "exnative_bif.empty_enumeration/1",
            Self::BifInspectEnumerable => "exnative_bif.inspect_enumerable/1",
            Self::BifKeysortFirst => "exnative_bif.keysort_first/2",
            Self::BifMapUpdate => "exnative_bif.map_update/4",
            Self::BifMapPathUpdate => "exnative_bif.map_update_path/4",
            Self::BifOnError => "exnative_bif.on_error/2",
            Self::BifCollectableOpen => "exnative_bif.collectable_open/1",
            Self::BifCollectablePrepend => "exnative_bif.collectable_prepend/2",
            Self::CollectableInto => "Collectable.into/1",
            Self::Enumerable(callback) => callback.intrinsic(),
            Self::EnumerableFunctionReduce => "exnative_bif.enumerable_function_reduce/6",
            Self::BitSize => "Kernel.bit_size/1",
            Self::ByteSize => "Kernel.byte_size/1",
            Self::BinaryPart => "Kernel.binary_part/3",
            Self::BinaryPartPair => "erlang.binary_part/2",
        }
    }

    /// Whether the adapter's emission needs the actor runtime, derived from
    /// the exhaustive capability grouping so that a new actor adapter is
    /// covered by being grouped there.
    pub fn requires_actor_runtime(self) -> bool {
        matches!(
            self.capability(),
            Capability::ACTOR_CONTEXT | Capability::TLS
        )
    }

    pub fn capability(self) -> Capability {
        match self {
            Self::StandardFileWrite => Capability::BINARY_STANDARD_DEVICE_OUTPUT,
            Self::FileHandle(_) => Capability::RAW_FILE,
            Self::PublicFileOpen { .. } => Capability::STDLIB_FILE_OPEN,
            Self::StandardInput { .. } => Capability::STANDARD_INPUT,
            Self::StdioIsTerminal => Capability::STANDARD_IO_TERMINAL,
            Self::Puts { device: false } | Self::WriteChars { device: false, .. } => {
                Capability::STDOUT
            }
            Self::Puts { device: true } | Self::WriteChars { device: true, .. } => {
                Capability::EXPLICIT_IO_DEVICE
            }
            Self::IoInspect { .. } | Self::IoInspectDevice => Capability::IO_INSPECTION,
            Self::KeywordGet { .. } => Capability::KEYWORD_LOOKUP,
            Self::Inspect { .. } | Self::AtomSpelling => Capability::SCALAR_INSPECTION,
            Self::MfaText => Capability::MFA_TEXT,
            Self::InspectConcat
            | Self::InspectBreak { .. }
            | Self::InspectGroup
            | Self::InspectNest { .. } => Capability::CUSTOM_INSPECT,
            Self::ExceptionMessage => Capability::EXCEPTION_MESSAGE,
            Self::ApplicationEnv(_) => Capability::APPLICATION_ENV,
            Self::ApplicationMetadata(_) => Capability::APPLICATION_METADATA,
            Self::Dictionary(_) => Capability::PROCESS_DICTIONARY,
            Self::PersistentTerm(_) => Capability::PERSISTENT_TERM,
            Self::LoggerPrimary(_) => Capability::LOGGER_PRIMARY_CONFIGURATION,
            Self::CaughtStackPrefix => Capability::CAUGHT_STACKTRACE,
            Self::StringToCharlist
            | Self::ListToString
            | Self::ListToCharlist
            | Self::ListChars => Capability::UTF8_CHARDATA,
            Self::OsGetenv(_) | Self::SystemEnv(_) => Capability::OS_ENVIRONMENT,
            Self::OsEnvironmentList(_) => Capability::OS_ENVIRONMENT_LIST,
            Self::SystemEnvironmentList => Capability::SYSTEM_ENVIRONMENT_LIST,
            Self::OsFindExecutable(_) => Capability::OS_FIND_EXECUTABLE,
            Self::SystemFindExecutable => Capability::SYSTEM_FIND_EXECUTABLE,
            Self::WorkingDirectory(_) => Capability::WORKING_DIRECTORY,
            Self::HomeDirectory(_) => Capability::HOME_DIRECTORY,
            Self::ReadFile { .. } => Capability::READ_FILE,
            Self::IoChardataToString => Capability::IO_CHARDATA_TO_STRING,
            Self::FileErrorFunction(_) => Capability::FILE_ERROR_FUNCTION,
            Self::FilesystemMutation(_) => Capability::FILESYSTEM_MUTATION,
            Self::WriteFile(_) | Self::WriteBinaryFile => Capability::WRITE_FILE,
            Self::CopyFile(_) => Capability::COPY_FILE,
            Self::FileTypeInfo { .. } => Capability::FILESYSTEM_TYPE,
            Self::ReadFileLink => Capability::FILESYSTEM_READ_LINK,
            Self::WildcardFiles => Capability::FILESYSTEM_WILDCARD,
            Self::SafeRelativePath => Capability::FILESYSTEM_SAFE_RELATIVE,
            Self::FilesystemPairOperation(FilesystemPairOperation::Rename) => {
                Capability::FILESYSTEM_RENAME
            }
            Self::FilesystemPairOperation(_) => Capability::FILESYSTEM_CREATE_LINK,
            Self::ListDirectory { .. } => Capability::LIST_DIRECTORY,
            Self::Grapheme(GraphemeOp::Codepoints | GraphemeOp::NextCodepoint) => {
                Capability::UTF8_CODEPOINTS
            }
            Self::UnicodeCodepoint | Self::UnicodeGrapheme => Capability::UTF8_CODEPOINTS,
            Self::ErlangStringLength => Capability::NESTED_UNICODE_GRAPHEME,
            Self::Grapheme(_) | Self::GraphemeRange(_) => Capability::UNICODE_GRAPHEME,
            Self::UnicodeNormalization(_) => Capability::UNICODE_NORMALIZATION,
            Self::UnicodeConversion(_) => Capability::UNICODE_CHARACTER_CONVERSION,
            Self::BinaryFunction(_) => Capability::BINARY_LIBRARY_FUNCTION,
            Self::Filename { .. } => Capability::FILENAME,
            Self::AccessFunction(_) => Capability::ACCESS_FUNCTION,
            Self::KernelPathFunction(_) => Capability::ACCESS_KEY_PATH,
            Self::StringUnicodeFunction(_) => Capability::STRING_UNICODE_FUNCTION,
            Self::StringUtf8(operation) => operation.capability(),
            Self::StringSplitter { .. } => Capability::STRING_SPLITTER,
            Self::StringReplace { .. } => Capability::STRING_REPLACE,
            Self::CompileBinaryPattern | Self::BinaryPatternNeedles => {
                Capability::COMPILED_BINARY_PATTERN
            }
            Self::BinaryMatch(_) => Capability::BINARY_FIRST_MATCH,
            Self::StringMyersDifference | Self::JaroSimilarity { .. } => {
                Capability::UNICODE_GRAPHEME
            }
            Self::Regex(_) | Self::RegexNames | Self::RegexReplace { .. } => Capability::REGEX,
            Self::RegexVersion { .. } => Capability::REGEX_VERSION,
            Self::RegexField { .. } | Self::RegexPattern => Capability::REGEX_METADATA,
            Self::RegexInspect
            | Self::RegexRawRun { .. }
            | Self::RegexImport
            | Self::RegexJit
            | Self::RegexTryJit
            | Self::RegexLoaded => Capability::REGEX,
            Self::RegexEscape => Capability::REGEX_ESCAPE,
            Self::CompileRegex { .. } => Capability::REGEX_COMPILE,
            Self::StringChars | Self::OptionalStringChars => Capability::STRING_INTERPOLATION,
            Self::AtomToBinary | Self::AtomToCharlist => Capability::ATOM_TO_BINARY,
            Self::FloatParse => Capability::FLOAT_PARSING,
            Self::Round => Capability::ROUND,
            Self::FloatToString { .. } => Capability::FLOAT_FORMATTING,
            Self::FloatScientific { .. } => Capability::FLOAT_SCIENTIFIC,
            Self::SplitWords => Capability::SPLIT_WORDS,
            Self::StringMatch(StringMatch::StartsWith) => Capability::BINARY_STARTS_WITH,
            Self::StringMatch(StringMatch::EndsWith) => Capability::BINARY_ENDS_WITH,
            Self::StringMatch(StringMatch::Contains) => Capability::BINARY_SEARCH,
            Self::ReplacePrefix => Capability::BINARY_REPLACE_PREFIX,
            Self::SplitPattern { .. } => Capability::SPLIT_PATTERN,
            Self::TrimWhitespace(_) => Capability::TRIM_WHITESPACE,
            Self::StringCase { .. } | Self::UnicodeTitlecase => Capability::STRING_CASE_CONVERSION,
            Self::PosixCalendar(PosixCalendar::ToLocal) => Capability::LOCAL_CALENDAR,
            Self::PosixCalendar(_) => Capability::POSIX_CALENDAR,
            Self::CalendarUnixFunction(_) => Capability::STDLIB_CALENDAR_UNIX,
            Self::FileInfo => Capability::FILE_INFO,
            Self::FileInfoFunction(_) => Capability::STDLIB_FILE_INFO,
            Self::TrimPattern(_) => Capability::TRIM_PATTERN,
            Self::Iterate(Iteration::ListMap) => Capability::MAP_LIST,
            Self::Iterate(Iteration::ListKeyMap(_)) | Self::ListKeyMap => Capability::LIST_KEYMAP,
            Self::Iterate(Iteration::EnumMap) => Capability::ENUM_MAP,
            Self::Iterate(Iteration::EnumMapJoin) => Capability::ENUM_MAP,
            Self::Iterate(Iteration::EnumFlatMap) => Capability::ENUM_FLAT_MAP,
            Self::Iterate(Iteration::EnumEach) => Capability::ENUM_EACH,
            Self::Iterate(Iteration::EnumFilter) => Capability::ENUM_FILTER,
            Self::Iterate(Iteration::MapNew) => Capability::MAP_NEW,
            Self::EnumReduce => Capability::ENUM_REDUCE,
            Self::EnumFromSource(_)
            | Self::EnumFinite(_)
            | Self::EnumOrdering(_)
            | Self::EnumIndexing(_)
            | Self::EnumExtrema(_) => Capability::ENUM_SOURCE_CONSUMER,
            Self::StreamCycleTimers(_) => Capability::STREAM_CYCLE_TIMERS,
            Self::MapSetFromSource(_) => Capability::MAP_SET_SOURCE,
            Self::CollectionChunk(_) => Capability::COLLECTION_CHUNK,
            Self::CollectionInto(_) => Capability::COLLECTION_INTO,
            Self::CollectionZip(_) => Capability::COLLECTION_ZIP,
            Self::ListAccess(_) => Capability::LIST_ACCESS,
            Self::BinaryContains => Capability::BINARY_SEARCH,
            Self::Argv => Capability::ARGV,
            Self::EtfServe(_) => Capability::ETF_WORKER,
            Self::TlsProviderReady => Capability::TLS,
            Self::Random(_) => Capability::RANDOM,
            Self::Extremum { .. } => Capability::COMPARISON,
            Self::ForeignCall | Self::ForeignSharedCall | Self::ForeignWithHandle => {
                Capability::C_FFI
            }
            Self::Node { .. } => Capability::NODE,
            Self::IoInputDevice => Capability::IO_INPUT_DEVICE,
            Self::IoScanCallback | Self::IoScanDispatch => Capability::FUNCTION_APPLY,
            Self::Ets(_)
            | Self::GlobalName(_)
            | Self::ActorSelf
            | Self::ActorYield
            | Self::ActorGroupLeader { .. }
            | Self::ActorSetGroupLeader { .. }
            | Self::ActorSpawn { .. }
            | Self::ActorLink { .. }
            | Self::ActorHibernate
            | Self::ActorSaveCalls
            | Self::ActorTrapExit
            | Self::ActorExitSignal
            | Self::ActorSend { .. }
            | Self::ActorMakeRef
            | Self::ActorIdentityText(_)
            | Self::ActorAlias { .. }
            | Self::ActorUnalias
            | Self::ActorAlive
            | Self::ActorRegister { .. }
            | Self::ActorUnregister
            | Self::ActorWhereis { .. }
            | Self::ActorList { .. }
            | Self::ActorInfo { .. }
            | Self::RegistryFunction(_)
            | Self::ActorMonitor { .. }
            | Self::ActorDemonitor { .. }
            | Self::ActorTimer(_)
            | Self::SupervisorStart { .. }
            | Self::ApplicationStart { .. }
            | Self::ApplicationStop { .. }
            | Self::Inet(_)
            | Self::SocketOptions(_)
            | Self::GenServer(_) => Capability::ACTOR_CONTEXT,
            Self::Tcp(_) => Capability::TCP,
            Self::Udp(_) => Capability::UDP,
            Self::InetText(adapter) => adapter.capability(),
            Self::InetFormatError => Capability::INET_ERROR_FORMATTING,
            Self::HostName => Capability::HOST_NAME,
            Self::SendFile(_) | Self::SendFileTo(_) => Capability::SEND_FILE,
            Self::DecodePacket => Capability::PACKET_DECODING,
            Self::Join { .. } | Self::IodataToBinary | Self::ListToBinary => {
                Capability::BINARY_ASSEMBLY
            }
            Self::IodataLength => Capability::IODATA,
            Self::RangeNew { step: false } => Capability::RANGE_CONSTRUCTION,
            Self::RangeNew { step: true } => Capability::RANGE_STEP,
            Self::IntegerUnary(_) | Self::IntegerBinary(_) => Capability::INTEGER_ARITHMETIC,
            Self::FloatUnary(_) | Self::FloatBinary(_) => Capability::FLOAT_ARITHMETIC,
            Self::Math(MathFunction::Constant { .. }) => Capability::MATH_CONSTANTS,
            Self::Math(MathFunction::Computed { call, .. }) => call.library.capability(),
            Self::ParseInteger
            | Self::ParseIntegerRadix
            | Self::ParseIntegerPrefix { .. }
            | Self::ParseIntegerChars { .. } => Capability::INTEGER_PARSING,
            Self::StrictFloat(_) => Capability::STRICT_FLOAT_PARSING,
            Self::ParseAtomChars { .. } => Capability::CHARLIST_ATOM_PARSING,
            Self::BinaryAtom(_) => Capability::BINARY_ATOM_PARSING,
            Self::FormatInteger
            | Self::FormatIntegerRadix
            | Self::FormatIntegerCharlist
            | Self::FormatIntegerCharlistRadix => Capability::INTEGER_FORMATTING,
            Self::ClockTime { .. } | Self::ConvertTimeUnit | Self::SystemTime(_) => {
                Capability::TIME
            }
            Self::DeprecatedTimeUnit => Capability::TIME_UNIT_WARNING,
            Self::SystemInfo(_) => Capability::SYSTEM_INFORMATION,
            Self::LocalNodes(false) => Capability::TYPED_LIST,
            Self::LocalNodes(true) => Capability::LOCAL_NODE_LIST,
            Self::NodeAlive => Capability::NODE,
            Self::PortableTermHash(_) => Capability::PORTABLE_TERM_HASH,
            Self::RegistryLockIdentity => Capability::REGISTRY_LOCK_IDENTITY,
            Self::UniqueInteger(_) => Capability::UNIQUE_INTEGER,
            Self::Compare(_) | Self::MapKeyOrder => Capability::COMPARISON,
            Self::TypePredicate(_) => Capability::TYPE_PREDICATES,
            Self::StrictBoolean(_) => Capability::BOOLEAN_STRICT,
            Self::ShortBoolean(_) | Self::BooleanNot | Self::ErlangError => {
                Capability::BOOLEAN_SHORT_CIRCUIT
            }
            Self::ErlangErrorArgs | Self::ErlangReraise => Capability::RAISE,
            Self::MessageException(_) | Self::NormalizeRaise | Self::UnicodeConversionException => {
                Capability::TYPED_STRUCT
            }
            Self::EnsureModule { .. } => Capability::MODULE_AVAILABILITY,
            Self::FunctionInfo { .. } | Self::FunctionMfa | Self::FunctionExported => {
                Capability::FUNCTION_INTROSPECTION
            }
            Self::FunctionIdentity => Capability::FUNCTION_IDENTITY,
            Self::FunctionCapture { .. } => Capability::FUNCTION_CAPTURE,
            Self::HasFunctionArity => Capability::FUNCTION_ARITY_TEST,
            Self::FunctionApply | Self::MfaApply | Self::CalendarCallback(_) => {
                Capability::FUNCTION_APPLY
            }
            Self::ListPredicate(ListPredicate::FindIndex) => Capability::ENUM_FIND_INDEX,
            Self::ListMember => Capability::LIST_MEMBERSHIP,
            Self::ListMyers { nested: false } => Capability::LIST_MYERS,
            Self::ListMyers { nested: true } => Capability::LIST_MYERS_NESTED,
            Self::ListKeySort => Capability::LIST_KEYSORT,
            Self::ListWrap => Capability::TYPED_LIST,
            Self::ListToTuple | Self::ListToTupleWidth(_) => Capability::TYPED_TUPLE,
            Self::ListImproper => Capability::IMPROPER_LIST_TEST,
            Self::ListDedup => Capability::ENUM_DEDUP,
            Self::ListPredicate(ListPredicate::SplitWith) => Capability::ENUM_SPLIT_WITH,
            Self::Transfer(TransferKind::Throw) => Capability::THROW,
            Self::Transfer(TransferKind::Exit) => Capability::EXIT,
            Self::MapGet
            | Self::MapGetDefault
            | Self::MapGetDefaultRaw
            | Self::MapGetRequired { .. }
            | Self::MapReplace { .. }
            | Self::MapReplacePresent
            | Self::ValidateStructResult
            | Self::MapFetchRequired
            | Self::AccessGet { .. }
            | Self::MapFetch { .. }
            | Self::MapPut { .. }
            | Self::MapHasKey(_)
            | Self::MapsFromList
            | Self::Maps(_)
            | Self::MapSize => Capability::TYPED_MAP,
            Self::ListLength
            | Self::ListEndpoint(..)
            | Self::ListAppend
            | Self::ListSubtract
            | Self::ListFlatten { .. } => Capability::TYPED_LIST,
            Self::ListSequence(_) | Self::ListDuplicate => Capability::LIST_ENUMERATION,
            Self::StreamIterate => Capability::STREAM_ITERATE,
            Self::StreamUnfold => Capability::STREAM_UNFOLD,
            Self::StreamResource => Capability::STREAM_RESOURCE,
            Self::StreamTake | Self::StreamTransform(_) => Capability::STREAM_TRANSFORM,
            Self::StreamFromSource(_) => Capability::STREAM_SOURCE_HELPER,
            Self::StreamComposition(_) => Capability::STREAM_COMPOSITION,
            Self::BinaryCopyOnce | Self::BinaryCopy => Capability::BINARY_COPY,
            Self::TupleSize
            | Self::TupleElement
            | Self::ErlangElement
            | Self::TupleSetElement { .. } => Capability::TYPED_TUPLE,
            Self::BifArgumentError | Self::BifEmptyEnumeration => Capability::RAISE,
            Self::BifInspectEnumerable => Capability::INSPECT,
            Self::BifKeysortFirst => Capability::STABLE_INTEGER_KEYSORT,
            Self::BifMapUpdate => Capability::FUSED_MAP_UPDATE,
            Self::BifMapPathUpdate => Capability::FUSED_MAP_PATH_UPDATE,
            Self::BifOnError => Capability::CLEANUP_ON_ERROR,
            Self::BifCollectableOpen => Capability::COLLECTABLE_OPEN,
            Self::BifCollectablePrepend => Capability::COLLECTABLE_PREPEND,
            Self::CollectableInto => Capability::COLLECTABLE_OPEN,
            Self::Enumerable(_) => Capability::ENUMERABLE_DISPATCH,
            Self::EnumerableFunctionReduce => Capability::ENUMERABLE_FUNCTION_REDUCTION,
            Self::BitSize | Self::ByteSize => Capability::BIT_SEGMENTS,
            Self::BinaryPart | Self::BinaryPartPair => Capability::BINARY_PART,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum StringCaseMode {
    Default,
    Ascii,
    Greek,
    Turkic,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum StringCaseTransform {
    OtpUpper,
    OtpLower,
    OtpFold,
    Lower,
    Upper,
    Capitalize,
}

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
pub enum PosixCalendar {
    ToUtc,
    FromUtc,
    ToLocal,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TrimOp {
    Both,
    Leading,
    Trailing,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum StringMatch {
    StartsWith,
    EndsWith,
    Contains,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ListAccess {
    Head,
    Tail,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum MapKeyCall {
    Map,
    Kernel,
    Erlang,
    ErlangMaps,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum GraphemeOp {
    Reverse,
    Codepoints,
    NextCodepoint,
    Length,
    Split,
    First,
    Last,
    Next,
    NextSize,
}

impl GraphemeOp {
    fn name(self) -> &'static str {
        match self {
            Self::Reverse => "String.reverse/1",
            Self::Codepoints => "String.codepoints/1",
            Self::NextCodepoint => "String.next_codepoint/1",
            Self::Length => "String.length/1",
            Self::Split => "String.graphemes/1",
            Self::First => "String.first/1",
            Self::Last => "String.last/1",
            Self::Next => "String.next_grapheme/1",
            Self::NextSize => "String.next_grapheme_size/1",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum GraphemeRange {
    At,
    SplitAt,
    Slice,
}

impl GraphemeRange {
    pub fn name(self) -> &'static str {
        match self {
            Self::At => "String.at/2",
            Self::SplitAt => "String.split_at/2",
            Self::Slice => "String.slice/3",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum RegexCall {
    JitMatch,
    JitRun,
    RegexFirst,
    StringFirst,
    Operator,
    Run,
    RunOptions,
    Scan,
    ScanOptions,
    Named,
    NamedOptions,
}

impl RegexCall {
    pub fn regex_first(self) -> bool {
        matches!(
            self,
            Self::RegexFirst
                | Self::JitMatch
                | Self::JitRun
                | Self::Run
                | Self::RunOptions
                | Self::Scan
                | Self::ScanOptions
                | Self::Named
                | Self::NamedOptions
        )
    }

    pub fn scans_all(self) -> bool {
        matches!(self, Self::Scan | Self::ScanOptions)
    }
}

fn regex_modifiers(modifiers: &[u8]) -> Result<Vec<RegexOption>, &[u8]> {
    let mut translated_modifiers = Vec::new();
    for (index, modifier) in modifiers.iter().enumerate() {
        let translated: &[RegexOption] = match modifier {
            b's' => &[RegexOption::Dotall, RegexOption::NewlineAnyCrlf],
            b'u' => &[RegexOption::Unicode, RegexOption::Ucp],
            b'i' => &[RegexOption::Caseless],
            b'x' => &[RegexOption::Extended],
            b'f' => &[RegexOption::Firstline],
            b'U' => &[RegexOption::Ungreedy],
            b'm' => &[RegexOption::Multiline],
            b'E' => &[RegexOption::Export],
            _ => return Err(&modifiers[index..]),
        };
        translated_modifiers.push(translated);
    }
    Ok(translated_modifiers
        .into_iter()
        .rev()
        .flatten()
        .copied()
        .collect())
}

fn regex_compile_option(option: &TypedExpr) -> Option<RegexOption> {
    match &option.kind {
        ExprKind::Atom(name) => RegexOption::from_atom(name),
        ExprKind::Tuple(fields) => {
            let [key, value] = fields.as_slice() else {
                return None;
            };
            (matches!(&key.kind, ExprKind::Atom(key) if key == "newline")
                && matches!(&value.kind, ExprKind::Atom(value) if value == "anycrlf"))
            .then_some(RegexOption::NewlineAnyCrlf)
        }
        _ => None,
    }
}

#[derive(Default)]
pub enum RegexCapture {
    #[default]
    All,
    First,
    Groups,
    None,
    AllNames,
    Names(Vec<Vec<u8>>),
    NamedMap,
}

impl RegexCapture {
    fn from_expression(kind: &ExprKind) -> Option<Self> {
        match kind {
            ExprKind::Atom(name) => match name.as_str() {
                "all" => Some(Self::All),
                "first" => Some(Self::First),
                "all_but_first" => Some(Self::Groups),
                "none" => Some(Self::None),
                "all_names" => Some(Self::AllNames),
                _ => None,
            },
            ExprKind::List { items, tail: None } if items.is_empty() => Some(Self::None),
            ExprKind::List { items, tail: None } => items
                .iter()
                .map(|item| match &item.kind {
                    ExprKind::Atom(name) => Some(name.as_bytes().to_vec()),
                    ExprKind::Binary(name) => Some(name.clone()),
                    _ => None,
                })
                .collect::<Option<Vec<_>>>()
                .map(Self::Names),
            _ => None,
        }
    }
}

pub struct RegexSplitOptions {
    pub parts: Option<usize>,
    pub trim: bool,
    pub include_captures: bool,
    pub on: RegexCapture,
}

pub enum StringSplitSettings {
    Static { parts: Option<usize>, trim: bool },
    Keyword(Box<TypedExpr>),
}

#[derive(Default)]
pub struct RegexRun {
    pub capture: RegexCapture,
    pub indices: bool,
    pub offsets: Vec<TypedExpr>,
}

pub struct RegexCompileResult {
    pub success: Type,
    pub failure: Type,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Native,
    Actor,
}

pub struct Program {
    pub static_atoms: Vec<String>,
    /// Modules a BEAM node running the project could load.
    pub available_modules: Vec<String>,
    pub frame_applications: BTreeMap<String, String>,
    pub undefined_exports: Option<Vec<(String, String, usize)>>,
    /// The frontend's directory, whose files source-map.json names relative
    /// to it.
    pub frontend_directory: Option<String>,
    pub target: Target,
    pub entry: FunctionId,
    /// Runs before the entry: the config/runtime.exs loader.
    pub prelude: Option<FunctionId>,
    pub on_load: Vec<FunctionId>,
    pub functions: BTreeMap<FunctionId, LoweredFunction>,
    /// The text of a struct's own inspector in an error message, by layout.
    pub message_inspections: BTreeMap<usize, TypedExpr>,
    /// The functions that only `message_inspections` call.
    pub message_functions: BTreeSet<FunctionId>,
    pub reachability: Reachability,
    pub shapes: Shapes,
    pub dispatchers: Vec<Dispatcher>,
    pub suspending: BTreeSet<FunctionId>,
    pub boxed_futures: BTreeSet<FunctionId>,
    pub actor_message: Option<Type>,
    pub ets_row: Option<Type>,
    pub actor_exit: Type,
    pub actor_failures: Option<ActorFailures>,
    pub foreign: BTreeMap<String, Prototype>,
    pub shared_foreign: Vec<Prototype>,
    pub transfer_type: Type,
    pub atom_words: atom_words::Domains,
    pub atom_inspections: BTreeMap<String, String>,
    #[cfg(feature = "independent")]
    pub local_dispatch: app_env::LocalDispatch,
    pub application_env: Vec<EnvCell>,
    pub application_lifecycle: Vec<app_env::ApplicationLifecycle>,
}

pub struct ActorFailures {
    pub raised_stack: Type,
    pub stack: Type,
    stack_body: Type,
    pub frame_argument: Type,
    pub location_value: Type,
    pub file: Type,
    pub error_info: Type,
    pub raised: BTreeMap<RaiseKind, FailureLayout>,
    pub library: BTreeMap<LibraryException, FailureLayout>,
    pub thrown: BTreeMap<Repr, FailureLayout>,
    pub erlang: BTreeMap<Repr, FailureLayout>,
    pub exceptions: BTreeMap<Repr, FailureLayout>,
    pub matched: BTreeMap<(MatchException, Repr), (Type, FailureLayout)>,
    pub bad_boolean: BTreeMap<Repr, (Type, FailureLayout)>,
    pub arithmetic: Option<ArithmeticFailureLayout>,
    pub raised_arithmetic: Option<Type>,
    pub badarg: Option<Type>,
    pub erlang_atom: Option<Type>,
    pub builtin_arguments: BTreeMap<Repr, Type>,
    pub argument_lists: builtin_call::ArgumentLists,
    pub source_arguments: BTreeMap<Repr, Type>,
    pub cond_clause: Option<Type>,
    pub timeout_value: Option<Type>,
    pub function_clause: Option<FunctionClauseFailureLayout>,
}

pub struct ArithmeticFailureLayout {
    pub operands: Type,
    pub reason: Type,
}

pub struct FunctionClauseFailureLayout {
    pub arguments: BTreeMap<Repr, Type>,
    pub reason: Type,
}

pub struct FailureLayout {
    pub payload: Type,
    pub reason: Type,
}

impl Program {
    pub fn updates_maps(&self) -> bool {
        self.functions.values().any(|function| {
            let mut found = false;
            function
                .body
                .walk(&mut |expr| found |= matches!(expr.kind, ExprKind::MapPut { .. }));
            found
        })
    }

    pub fn match_exception_terms(&self) -> Vec<Type> {
        let mut terms = Vec::new();
        if let Some(failures) = &self.actor_failures {
            terms.extend(failures.matched.values().map(|(ty, _)| *ty));
            terms.extend(failures.erlang.values().map(|layout| layout.payload));
            terms.extend(failures.bad_boolean.values().map(|(ty, _)| *ty));
            terms.extend(failures.builtin_arguments.values().copied());
            terms.extend(failures.source_arguments.values().copied());
            if let Some(layout) = &failures.function_clause {
                terms.extend(layout.arguments.values().copied());
            }
        }
        for function in self.functions.values() {
            function.body.walk(&mut |expr| {
                for (exception, ty) in match_exception_terms(&expr.kind) {
                    if (self
                        .reachability
                        .capabilities
                        .contains_key(&Capability::CATCH_ERROR)
                        || self
                            .reachability
                            .capabilities
                            .contains_key(&exception.binding_capability()))
                        && can_retain_exception_term(&self.shapes, self.target, ty)
                    {
                        terms.push(ty);
                    }
                }
                if (self
                    .reachability
                    .capabilities
                    .contains_key(&Capability::CATCH_ERROR)
                    || self
                        .reachability
                        .capabilities
                        .contains_key(&Capability::RESCUE_BAD_BOOLEAN_ERROR))
                    && let Some(ty) = bad_boolean_term(&expr.kind)
                    && can_retain_exception_term(&self.shapes, self.target, ty)
                {
                    terms.push(ty);
                }
                if (self
                    .reachability
                    .capabilities
                    .contains_key(&Capability::CATCH_ERROR)
                    || self
                        .reachability
                        .capabilities
                        .contains_key(&Capability::RESCUE_ERLANG_ERROR))
                    && let Some(ty) = erlang_error_term(&expr.kind)
                    && can_retain_exception_term(&self.shapes, self.target, ty)
                {
                    terms.push(ty);
                }
            });
        }
        terms.sort_by_key(|&ty| self.shapes.repr(ty));
        terms.dedup_by_key(|ty| self.shapes.repr(*ty));
        terms
    }

    pub fn uses_bigint(&self) -> bool {
        self.reachability
            .capabilities
            .contains_key(&Capability::BIGINT)
    }

    pub fn uses_graphemes(&self) -> bool {
        self.reachability
            .capabilities
            .contains_key(&Capability::UNICODE_GRAPHEME)
            || (self
                .reachability
                .capabilities
                .contains_key(&Capability::UNICODE_ATOM)
                && self.uses_key_hints())
    }

    /// Whether a KeyError report can suggest similar keys: a dot access
    /// that can miss, or a raised KeyError struct.
    pub fn uses_key_hints(&self) -> bool {
        let capabilities = &self.reachability.capabilities;
        capabilities.contains_key(&Capability::DOT_FIELD_MISSING)
            || capabilities.contains_key(&Capability::RAISE_KEY_ERROR)
    }

    pub fn uses_regex(&self) -> bool {
        let capabilities = &self.reachability.capabilities;
        capabilities.contains_key(&Capability::REGEX)
            || capabilities.contains_key(&Capability::REGEX_VERSION)
    }

    pub fn uses_regex_jit(&self) -> bool {
        self.reachability
            .capabilities
            .contains_key(&Capability::REGEX_JIT)
    }

    pub fn uses_float_text(&self) -> bool {
        self.reachability
            .capabilities
            .contains_key(&Capability::FLOAT_FORMATTING)
    }

    pub fn uses_float_diagnostic_text(&self) -> bool {
        self.reachability
            .capabilities
            .contains_key(&Capability::FLOAT_DIAGNOSTIC_FORMATTING)
    }

    pub fn links_float_text(&self) -> bool {
        self.uses_float_text() || self.uses_float_diagnostic_text()
    }

    pub fn enable_float_diagnostic_text(&mut self) {
        if self.target != Target::Native || self.links_float_text() {
            return;
        }
        let path = self
            .functions
            .iter()
            .filter(|(_, function)| {
                matches!(
                    function.direct_float_frame,
                    Some(DirectFloatFrame::Multiply)
                )
            })
            .find_map(|(id, _)| self.reachability.functions.get(&id.to_string()));
        if let Some(path) = path {
            let capability = Capability::FLOAT_DIAGNOSTIC_FORMATTING;
            let mut path = path.clone();
            path.push(capability.into());
            self.reachability.capabilities.insert(capability, path);
            self.reachability.dependencies.push("otp-ryu".into());
        }
    }

    pub fn uses_math(&self) -> bool {
        MathLibrary::ALL
            .into_iter()
            .any(|library| self.uses_math_library(library))
    }

    pub fn uses_math_library(&self, library: MathLibrary) -> bool {
        self.reachability
            .capabilities
            .contains_key(&library.capability())
    }

    pub fn uses_local_calendar(&self) -> bool {
        self.reachability
            .capabilities
            .contains_key(&Capability::LOCAL_CALENDAR)
    }

    pub fn uses_tcp(&self) -> bool {
        self.reachability
            .capabilities
            .contains_key(&Capability::TCP)
    }

    pub fn uses_tls(&self) -> bool {
        self.reachability
            .capabilities
            .contains_key(&Capability::TLS)
    }

    pub fn uses_udp(&self) -> bool {
        self.reachability
            .capabilities
            .contains_key(&Capability::UDP)
    }

    pub fn uses_network(&self) -> bool {
        self.uses_tcp() || self.uses_udp()
    }
}

#[derive(Clone, Serialize)]
pub struct Reachability {
    pub adapter_registry: u8,
    pub entry: String,
    pub functions: BTreeMap<String, Vec<String>>,
    pub excluded_functions: Vec<String>,
    pub adapters: BTreeMap<String, Vec<String>>,
    pub capabilities: BTreeMap<Capability, Vec<String>>,
    pub dependencies: Vec<String>,
    /// Reached functions that come from original Elixir or Erlang code, by
    /// source: `library:Module` for captured or translated modules and
    /// `injected:Module` for definitions a standard macro added, and
    /// `adapted:Module` for runtime ports (see docs/plan_context/original-code-measure.md).
    pub original: BTreeMap<String, BTreeSet<String>>,
    pub original_macro_expansions: BTreeMap<String, BTreeMap<String, u64>>,
    pub unmeasured_macro_functions: BTreeSet<String>,
}

pub struct LoweredFunction {
    /// Determined before instance naming or stack frame attribution.
    pub native_keyword_fetch: bool,
    pub native_map_pop: bool,
    pub native_keyword_put: bool,
    pub native_map_into: bool,
    pub native_helper: bool,
    pub span: Span,
    pub origin: FunctionId,
    pub native_frame_file: Option<String>,
    pub origin_verified: bool,
    pub direct_float_frame: Option<DirectFloatFrame>,
    pub params: Vec<(u32, Type)>,
    pub body: TypedExpr,
    pub beam_proves_no_return: bool,
    pub tail: FunctionTail,
}

pub struct TypedExpr {
    pub id: String,
    pub span: Span,
    pub ty: Type,
    pub kind: ExprKind,
}

impl TypedExpr {
    pub(crate) fn uses_caught_stack(&self) -> bool {
        let mut used = false;
        self.walk(&mut |expression| {
            used |= matches!(expression.kind, ExprKind::TryStacktrace { .. });
        });
        used
    }

    pub fn bad_argument_payload(&self) -> Option<&TypedExpr> {
        match &self.kind {
            ExprKind::Tuple(fields) if self.first_tuple_atom() == Some("badarg") => {
                match fields.as_slice() {
                    [_, payload] => Some(payload),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    pub fn actor_timeout_failure_span(&self) -> Option<&Span> {
        match &self.kind {
            ExprKind::ActorWait {
                timeout_failure, ..
            }
            | ExprKind::ActorReceive {
                timeout_failure, ..
            } => timeout_failure.as_ref(),
            ExprKind::GenServerStart(plan) => plan.options.timeout.as_ref().map(|expr| &expr.span),
            _ => None,
        }
    }

    pub fn first_tuple_atom(&self) -> Option<&str> {
        self.tuple_atom_at(0)
    }

    fn tuple_atom_at(&self, index: usize) -> Option<&str> {
        match &self.kind {
            ExprKind::Tuple(items) => items.get(index).and_then(|item| match &item.kind {
                ExprKind::Atom(atom) => Some(atom.as_str()),
                _ => None,
            }),
            ExprKind::Block(items) => items.last()?.tuple_atom_at(index),
            ExprKind::Case { clauses, .. } => {
                let mut returning = clauses.iter().filter(|clause| !clause.body.diverges());
                let tag = returning.next()?.body.tuple_atom_at(index)?;
                returning
                    .all(|clause| clause.body.tuple_atom_at(index) == Some(tag))
                    .then_some(tag)
            }
            _ => None,
        }
    }

    pub fn suspends(&self, functions: &BTreeSet<FunctionId>) -> bool {
        match &self.kind {
            ExprKind::ActorHibernate { .. }
            | ExprKind::ActorWait { .. }
            | ExprKind::ActorYield
            | ExprKind::TlsProviderReady
            | ExprKind::ActorReceive { .. }
            | ExprKind::ActorExitSignal { .. }
            | ExprKind::StandardInput {
                asynchronous: true, ..
            }
            | ExprKind::SupervisorStart(_)
            | ExprKind::ApplicationStart(_)
            | ExprKind::ApplicationStop { .. }
            | ExprKind::GenServerStart(_) => true,
            ExprKind::GenServerRequest(request) if request.call.is_some() => true,
            ExprKind::EnvironmentCall(call) if call.queued => true,
            ExprKind::EnvironmentSuspend(_) => true,
            ExprKind::Tcp(call) if call.operation.suspends() => true,
            ExprKind::Udp(call) if call.operation.suspends() => true,
            ExprKind::Inet(call) if call.suspends => true,
            ExprKind::SendFile(_) => true,
            ExprKind::ActorSpawn {
                callback, settings, ..
            } => {
                callback.suspends(functions)
                    || settings
                        .as_ref()
                        .is_some_and(|settings| settings.option_list.suspends(functions))
            }
            ExprKind::EtfServe { callback, .. } => callback.suspends(functions),
            ExprKind::Call(id, _) if functions.contains(id) => true,
            _ => self.children().any(|child| child.suspends(functions)),
        }
    }

    pub fn children(&self) -> impl Iterator<Item = &Self> {
        use std::slice::from_ref;
        let (left, right, default): (&[Self], &[Self], Option<&Self>) = match &self.kind {
            ExprKind::Call(_, items)
            | ExprKind::TailCall { args: items, .. }
            | ExprKind::Block(items)
            | ExprKind::Tuple(items)
            | ExprKind::BinaryPart { args: items, .. }
            | ExprKind::Math(_, items)
            | ExprKind::Tcp(TcpCall { args: items, .. })
            | ExprKind::FileHandle(FileHandleCall {
                arguments: items, ..
            })
            | ExprKind::Udp(UdpCall { args: items, .. })
            | ExprKind::Inet(InetCall { args: items, .. })
            | ExprKind::SendFile(SendFileCall { args: items, .. })
            | ExprKind::InetText(InetTextCall { args: items, .. })
            | ExprKind::SocketOptions(SocketOptionsCall { args: items, .. })
            | ExprKind::ActorTimer(TimerCall { args: items, .. })
            | ExprKind::Filename(_, items)
            | ExprKind::GlobalName(_, items, _)
            | ExprKind::Ets(EtsCall { args: items, .. })
            | ExprKind::Case {
                subjects: items, ..
            }
            | ExprKind::ClockTime {
                operands: items, ..
            }
            | ExprKind::Maps {
                operands: items, ..
            }
            | ExprKind::ConvertTimeUnit {
                operands: items, ..
            } => (items, &[], None),
            ExprKind::WriteBinaryFile { operands, .. } => (operands.as_slice(), &[], None),
            ExprKind::FileInfo(call) => (call.operands.as_slice(), &[], None),
            ExprKind::DecodePacket(call) => (call.args.as_slice(), &[], None),
            ExprKind::BinaryMatch(call) => (call.args.as_slice(), &[], None),
            ExprKind::FilesystemPairOperation { paths, .. }
            | ExprKind::SafeRelativePath { paths, .. }
            | ExprKind::WildcardFiles(WildcardCall {
                arguments: paths, ..
            }) => (paths.as_slice(), &[], None),
            ExprKind::CopyFile { paths, limit, .. } => (paths.as_slice(), &[], limit.as_deref()),
            ExprKind::ForeignCall {
                arguments,
                library,
                callback,
                ..
            } => (
                library.as_deref().map_or(&[], from_ref),
                arguments,
                callback.as_deref().map(|callback| &callback.body),
            ),
            ExprKind::ForeignScope {
                arguments,
                callback,
                body,
                ..
            } => (arguments, from_ref(callback.as_ref()), Some(body.as_ref())),
            ExprKind::List { items, tail } => (items, &[], tail.as_deref()),
            ExprKind::SystemEnv { name, default, .. }
            | ExprKind::OsGetenv { name, default, .. }
            | ExprKind::FindExecutable {
                name,
                path: default,
                ..
            }
            | ExprKind::ReadFile {
                path: name,
                options: default,
                ..
            }
            | ExprKind::StandardInput {
                prompt: name,
                count: default,
                ..
            }
            | ExprKind::FileTypeInfo {
                path: name,
                options: default,
                ..
            } => (from_ref(name.as_ref()), &[], default.as_deref()),
            ExprKind::InspectValue { value, custom, .. } => (
                from_ref(value),
                custom
                    .as_ref()
                    .map_or(&[], |dispatch| dispatch.calls.as_slice()),
                None,
            ),
            ExprKind::ConsVariants { items, tail, .. } => (items, &[], Some(tail.as_ref())),
            ExprKind::Puts(value, _, _)
            | ExprKind::DeprecatedTimeUnit { caller: value, .. }
            | ExprKind::ActorAlive(value)
            | ExprKind::ActorIdentityText(_, value)
            | ExprKind::ActorUnregister(value)
            | ExprKind::ActorWhereis { name: value, .. }
            | ExprKind::ActorUnalias {
                reference: value, ..
            }
            | ExprKind::ActorLink { pid: value, .. }
            | ExprKind::ActorTrapExit(value)
            | ExprKind::ActorAlias(Some(value))
            | ExprKind::UniqueInteger(Some(value))
            | ExprKind::ApplicationProcessOwner {
                value: Some(value), ..
            }
            | ExprKind::ActorDemonitor {
                reference: value, ..
            }
            | ExprKind::InspectScalar(value)
            | ExprKind::FlattenInspectionDocument { value, .. }
            | ExprKind::RecursiveList(value)
            | ExprKind::WidenImproperList(value)
            | ExprKind::RecursiveMapReturn { value, .. }
            | ExprKind::BuiltinExceptionMessage(_, value)
            | ExprKind::FunctionClauseMessage {
                exception: value, ..
            }
            | ExprKind::IntegerUnary(_, value)
            | ExprKind::FloatUnary(_, value)
            | ExprKind::TypePredicate(_, value)
            | ExprKind::MapSize { value, .. }
            | ExprKind::ListLength { value, .. }
            | ExprKind::TupleSize { value, .. }
            | ExprKind::BitLengthCheck { value, .. }
            | ExprKind::BitLiteralCheck { value, .. }
            | ExprKind::BitSize { value, .. }
            | ExprKind::BitPopulation(value)
            | ExprKind::ForYield { value, .. }
            | ExprKind::StringToCharlist(value)
            | ExprKind::FloatScientific(value)
            | ExprKind::ListDirectory { path: value, .. }
            | ExprKind::FilesystemMutation { path: value, .. }
            | ExprKind::ReadFileLink { path: value, .. }
            | ExprKind::RegexNames(value)
            | ExprKind::RegexProgramLoaded(value)
            | ExprKind::RegexProgramImport(value)
            | ExprKind::RegexJit(value, _)
            | ExprKind::RegexEscape(value)
            | ExprKind::SplitWords(value)
            | ExprKind::ListWrap { value, .. }
            | ExprKind::ListIntegerKeySort(value)
            | ExprKind::StrictFloat(_, value)
            | ExprKind::ListAtomParse { value, .. }
            | ExprKind::ListImproper(value)
            | ExprKind::ListDedup { value, .. }
            | ExprKind::AtomWords(value)
            | ExprKind::TrimWhitespace(_, value)
            | ExprKind::StringCase { value, .. }
            | ExprKind::UnicodeTitlecase { value, .. }
            | ExprKind::UnicodeListTitlecase(value)
            | ExprKind::PosixCalendar(_, value)
            | ExprKind::ListAccess(_, value)
            | ExprKind::Iodata { value, .. }
            | ExprKind::StringChars(value)
            | ExprKind::AtomSpelling(_, value)
            | ExprKind::AtomToBinary { value, .. }
            | ExprKind::FloatParse { value, .. }
            | ExprKind::RoundFloat(value)
            | ExprKind::Grapheme(_, value)
            | ExprKind::UnicodeCodepoint { value, .. }
            | ExprKind::FlatUnicodeCodepoint(FlatCodepointCall { value, .. })
            | ExprKind::ImproperUnicodeCodepoint(ImproperCodepointCall { value, .. })
            | ExprKind::NestedUnicodeCodepoint(NestedCodepointCall { value, .. })
            | ExprKind::NestedUnicodeGrapheme(NestedGraphemeCall { value, .. })
            | ExprKind::ErlangStringLength(GraphemeLengthCall { value, .. })
            | ExprKind::CompileBinaryPattern(value)
            | ExprKind::UnicodeNormalization { value, .. }
            | ExprKind::LegacyRandomSeed(value, _)
            | ExprKind::LegacyRandomUniform(value)
            | ExprKind::BoundedRandom(value)
            | ExprKind::SeedRandom(_, value)
            | ExprKind::Shuffle(value)
            | ExprKind::ChardataToBinary { value, .. }
            | ExprKind::BooleanNot(value)
            | ExprKind::Discard(value)
            | ExprKind::FunctionArity(value, _)
            | ExprKind::BadArity {
                arguments: value, ..
            }
            | ExprKind::UndefinedMfa {
                arguments: value, ..
            }
            | ExprKind::UndefinedExternalCall { module: value, .. }
            | ExprKind::BadFunction(value)
            | ExprKind::BifArgumentError {
                details:
                    BifArgumentDetails::Computed(value) | BifArgumentDetails::InvalidModule(value, ..),
                ..
            }
            | ExprKind::Raise(_, value, _)
            | ExprKind::ActorIoInputDevice { value, .. }
            | ExprKind::ErlangRaise { reason: value, .. }
            | ExprKind::ErlangAtomRaise { reason: value, .. }
            | ExprKind::ErlangMatchRaise { value, .. }
            | ExprKind::CharlistGrapheme { value, .. }
            | ExprKind::UnicodeGrapheme { value, .. }
            | ExprKind::RaiseKeyError {
                exception: value, ..
            }
            | ExprKind::RaiseException {
                exception: value, ..
            }
            | ExprKind::Transfer(_, value, _)
            | ExprKind::ForUpdate { value, .. }
            | ExprKind::Project { value, .. }
            | ExprKind::MapField { value, .. }
            | ExprKind::KeyExceptionMessage {
                exception: value, ..
            } => (from_ref(value.as_ref()), &[], None),
            ExprKind::UnicodeConversion(call) => (
                from_ref(call.value.as_ref()),
                call.input_encoding.dynamic().map_or(&[], from_ref),
                call.output_encoding.dynamic(),
            ),
            ExprKind::BadBoolean {
                operation, value, ..
            } => (from_ref(operation.as_ref()), from_ref(value.as_ref()), None),
            ExprKind::ExceptionMessage { exception, call } => {
                (from_ref(exception.as_ref()), from_ref(call.as_ref()), None)
            }
            ExprKind::ForCollect { body, seed, .. } => {
                (from_ref(body.as_ref()), &[], seed.as_deref())
            }
            ExprKind::ForCustomCollect { body, .. } => (from_ref(body.as_ref()), &[], None),
            ExprKind::EnvRead {
                present, absent, ..
            } => (from_ref(present.as_ref()), &[], absent.as_deref()),
            ExprKind::EnvWrite { value, .. } => (&[], &[], value.as_deref()),
            ExprKind::PersistentTermSnapshot(snapshot)
            | ExprKind::LoggerPrimaryTransaction(snapshot) => {
                (from_ref(snapshot.as_ref()), &[], None)
            }
            ExprKind::EnvBatchWrite { values, .. } => (values, &[], None),
            ExprKind::EnvironmentCall(call) => (&call.arguments, &[], Some(call.action.as_ref())),
            ExprKind::EnvIfLoaded {
                loaded, unloaded, ..
            } => (from_ref(loaded.as_ref()), &[], Some(unloaded.as_ref())),
            ExprKind::RegexCompile { source, terms, .. } => {
                (from_ref(source.as_ref()), &[], terms.as_deref())
            }
            ExprKind::RegexRawRun { operands, settings } => (
                operands.as_ref(),
                settings
                    .bad_offsets
                    .as_deref()
                    .map_or(&[], |errors| errors.as_slice()),
                Some(&settings.bad_pattern),
            ),
            ExprKind::Dictionary {
                action,
                present,
                absent,
                ..
            } => (
                match action {
                    DictAction::Store(value) => from_ref(value.as_ref()),
                    DictAction::Read | DictAction::Erase => &[],
                },
                from_ref(present.as_ref()),
                Some(absent.as_ref()),
            ),
            ExprKind::GenServerReply(reply) => {
                (from_ref(&reply.from), from_ref(&reply.value), None)
            }
            ExprKind::GenServerRequest(request) => (
                from_ref(&request.destination),
                from_ref(&request.payload),
                request.call.as_ref().map(|call| &call.timeout),
            ),
            ExprKind::GenServerStart(plan) => (
                from_ref(&plan.argument),
                from_ref(&plan.init),
                plan.options.name.as_ref(),
            ),
            ExprKind::ForTake { body, .. } | ExprKind::ForTakeItem(body) => {
                (from_ref(body.as_ref()), &[], None)
            }
            ExprKind::ForEnumerable { prepare, body } => (from_ref(prepare), from_ref(body), None),
            ExprKind::ActorReceive { matcher, after, .. } => {
                let (duration, body) =
                    after.as_ref().map_or((&[][..], None), |(duration, body)| {
                        (from_ref(duration.as_ref()), Some(body.as_ref()))
                    });
                (from_ref(matcher.as_ref()), duration, body)
            }
            ExprKind::ActorMonitor {
                target, options, ..
            } => (
                from_ref(target),
                options.as_deref().map_or(&[], from_ref),
                None,
            ),
            ExprKind::TryHandle { body, success, .. } => {
                (from_ref(body.as_ref()), &[], success.as_deref())
            }
            ExprKind::ForLoop {
                source,
                body,
                domain,
            } => {
                let frame = match domain {
                    ForDomain::VariableBits { measure } => Some(measure.as_ref()),
                    _ => None,
                };
                (from_ref(source.as_ref()), from_ref(body.as_ref()), frame)
            }
            ExprKind::ListEndpoint { list, default, .. } => {
                (from_ref(list.as_ref()), &[], default.as_deref())
            }
            ExprKind::GraphemeRange {
                text, index, count, ..
            } => (from_ref(text), from_ref(index), count.as_deref()),
            ExprKind::ListSequence { list, index, .. } => {
                (from_ref(list.as_ref()), &[], index.as_deref())
            }
            ExprKind::ListAppend(left, right)
            | ExprKind::ListSubtract { left, right, .. }
            | ExprKind::ListAppendTail { left, right, .. }
            | ExprKind::ListDuplicate(left, right) => (from_ref(left), from_ref(right), None),
            ExprKind::ListMyers {
                left,
                right,
                nested,
                ..
            } => (
                from_ref(left),
                from_ref(right),
                nested.as_ref().map(|diff| &diff.callback),
            ),
            ExprKind::TrimPattern(_, value, pattern) => (from_ref(value), from_ref(pattern), None),
            ExprKind::BinaryCopy(text, count) => {
                (from_ref(text), count.as_deref().map_or(&[], from_ref), None)
            }
            ExprKind::TupleSet { tuple, value, .. } => (from_ref(tuple), from_ref(value), None),
            ExprKind::DynamicTupleSet(operation) => {
                let (first, second) = if operation.zero_based {
                    (&operation.tuple, &operation.index)
                } else {
                    (&operation.index, &operation.tuple)
                };
                (
                    from_ref(first.as_ref()),
                    from_ref(second.as_ref()),
                    Some(&operation.value),
                )
            }
            ExprKind::BadMap { value, arguments } => (from_ref(value), from_ref(arguments), None),
            ExprKind::ListFlatten { list, tail } => (from_ref(list), &[], tail.as_deref()),
            ExprKind::MapUpdateSame {
                arguments,
                update,
                missing,
                ..
            } => (arguments.as_slice(), from_ref(update), Some(missing)),
            ExprKind::MapFetch {
                map,
                key,
                key_first,
                ..
            }
            | ExprKind::MapHasKey {
                map,
                key,
                key_first,
                ..
            } => {
                let (first, second) = if *key_first { (key, map) } else { (map, key) };
                (from_ref(first.as_ref()), from_ref(second.as_ref()), None)
            }
            ExprKind::MapPut {
                map,
                key,
                value,
                map_first,
                ..
            } => {
                let (first, second, third) = if *map_first {
                    (map, key, value)
                } else {
                    (key, value, map)
                };
                (
                    from_ref(first.as_ref()),
                    from_ref(second.as_ref()),
                    Some(third.as_ref()),
                )
            }
            ExprKind::MapReplace(replacement) => (&replacement.operands, &[], None),
            ExprKind::ValidateStructResult(result) => (&result.operands, &[], None),
            ExprKind::IntegerRadix { value, radix, .. }
            | ExprKind::IntegerPrefix { value, radix, .. } => {
                (from_ref(value.as_ref()), &[], radix.as_deref())
            }
            ExprKind::StringUtf8 { arguments, .. } => (arguments.as_slice(), &[], None),
            ExprKind::BinaryAtom(BinaryAtomCall {
                value, encoding, ..
            }) => (from_ref(value.as_ref()), &[], encoding.as_deref()),
            ExprKind::IntegerBinary(_, left, right)
            | ExprKind::FloatBinary(_, left, right)
            | ExprKind::DynamicTupleElement {
                tuple: left,
                index: right,
                ..
            }
            | ExprKind::Compare(_, left, right)
            | ExprKind::MapKeyOrder(left, right)
            | ExprKind::Extremum(_, left, right)
            | ExprKind::StringMyersDifference(left, right)
            | ExprKind::JaroSimilarity { left, right, .. }
            | ExprKind::BinaryPatternNeedles {
                tag: left,
                reference: right,
                ..
            }
            | ExprKind::Regex { left, right, .. }
            | ExprKind::ShortBoolean(_, left, right)
            | ExprKind::StrictBoolean(_, left, right)
            | ExprKind::TryAfter {
                body: left,
                cleanup: right,
                ..
            }
            | ExprKind::ActorWait {
                timeout: left,
                after: right,
                ..
            }
            | ExprKind::NativeWait {
                timeout: left,
                after: right,
            }
            | ExprKind::ActorExitSignal {
                pid: left,
                reason: right,
                ..
            }
            | ExprKind::EtfServe {
                callback: left,
                body: right,
                ..
            }
            | ExprKind::ActorRegister {
                pid: left,
                name: right,
                ..
            }
            | ExprKind::ForFilter {
                condition: left,
                body: right,
            }
            | ExprKind::ListPredicate {
                source: left,
                predicate: right,
                ..
            }
            | ExprKind::RegexSplit {
                text: left,
                regex: right,
                ..
            }
            | ExprKind::HasFunctionArity(left, right)
            | ExprKind::ListMember(left, right)
            | ExprKind::StringMatch(_, left, right) => {
                (from_ref(left.as_ref()), from_ref(right.as_ref()), None)
            }
            ExprKind::ActorSend {
                pid,
                value,
                options,
            } => (
                from_ref(pid.as_ref()),
                from_ref(value.as_ref()),
                options.as_deref(),
            ),
            ExprKind::SplitPattern {
                text,
                pattern,
                options,
                ..
            } => (
                from_ref(text.as_ref()),
                from_ref(pattern.as_ref()),
                match options {
                    StringSplitSettings::Static { .. } => None,
                    StringSplitSettings::Keyword(value) => Some(value.as_ref()),
                },
            ),
            ExprKind::ActorSaveCalls(args) => (args.as_slice(), &[], None),
            ExprKind::ActorHibernate { callback, body } => {
                (from_ref(callback.as_ref()), from_ref(body.as_ref()), None)
            }
            ExprKind::ActorSpawn {
                callback,
                body,
                settings,
                ..
            } => (
                from_ref(callback.as_ref()),
                from_ref(body.as_ref()),
                settings.as_ref().map(|settings| &settings.option_list),
            ),
            ExprKind::ProcessInfo(call) => (
                from_ref(call.pid.as_ref()),
                call.item.as_deref().map_or(&[][..], from_ref),
                call.snapshot.as_deref(),
            ),
            ExprKind::ActorSetGroupLeader { first, second, .. } => {
                (from_ref(first.as_ref()), from_ref(second.as_ref()), None)
            }
            ExprKind::RangeNew {
                first: left,
                last: right,
                step,
            } => (
                from_ref(left.as_ref()),
                from_ref(right.as_ref()),
                step.as_deref(),
            ),
            ExprKind::Join {
                items,
                separator,
                conversion,
            } => (
                from_ref(items.as_ref()),
                from_ref(separator.as_ref()),
                conversion.as_ref().map(|(_, value)| value.as_ref()),
            ),
            ExprKind::ReplacePrefix {
                subject,
                prefix,
                replacement,
            } => (
                from_ref(subject.as_ref()),
                from_ref(prefix.as_ref()),
                Some(replacement.as_ref()),
            ),
            ExprKind::MfaText {
                module,
                function,
                suffix,
            } => (
                from_ref(module.as_ref()),
                from_ref(function.as_ref()),
                Some(suffix.as_ref()),
            ),
            ExprKind::ForReduce {
                source,
                initial,
                body,
                ..
            } => (
                from_ref(source.as_ref()),
                from_ref(initial.as_ref()),
                Some(body.as_ref()),
            ),
            ExprKind::StreamConsume {
                stream,
                bound,
                next,
                ..
            } => (
                from_ref(stream.as_ref()),
                from_ref(bound.as_ref()),
                Some(next.as_ref()),
            ),
            ExprKind::ResourceConsume {
                stream,
                bound,
                callbacks,
                ..
            } => (
                from_ref(stream.as_ref()),
                callbacks.as_slice(),
                Some(bound.as_ref()),
            ),
            ExprKind::RegexReplace {
                arguments,
                callback,
                ..
            } => (
                arguments.as_ref(),
                &[],
                callback.as_ref().map(|(_, body)| body.as_ref()),
            ),
            ExprKind::MapGet {
                map, key, default, ..
            } => (
                from_ref(map.as_ref()),
                from_ref(key.as_ref()),
                default.as_deref(),
            ),
            ExprKind::MapGetRequired {
                map,
                key,
                key_first,
                ..
            } => {
                if *key_first {
                    (from_ref(key.as_ref()), from_ref(map.as_ref()), None)
                } else {
                    (from_ref(map.as_ref()), from_ref(key.as_ref()), None)
                }
            }
            ExprKind::KeywordGet {
                list, key, default, ..
            } => (from_ref(list), from_ref(key), default.as_deref()),
            ExprKind::SystemInfo(call) => (&[], &[], call.item.as_deref()),
            ExprKind::WorkingDirectory(_) | ExprKind::HostName => (&[], &[], None),
            ExprKind::HomeDirectory { .. } => (&[], &[], None),
            ExprKind::OsEnvironmentList(_) => (&[], &[], None),
            ExprKind::LocalNodes(item) => (from_ref(item), &[], None),
            ExprKind::PortableTermHash { term, range } => {
                (from_ref(term.as_ref()), &[], range.as_deref())
            }
            ExprKind::RegistryLockIdentity(key) => (from_ref(key.as_ref()), &[], None),
            ExprKind::Binary(_)
            | ExprKind::RegexVersion { .. }
            | ExprKind::RegexProgram { .. }
            | ExprKind::Bitstring { .. }
            | ExprKind::BitBuild(_)
            | ExprKind::Atom(_)
            | ExprKind::StdioIsTerminal(_)
            | ExprKind::Integer(_)
            | ExprKind::LargeInteger(_)
            | ExprKind::Float(_)
            | ExprKind::Variable(_)
            | ExprKind::FunctionRef
            | ExprKind::TryValue
            | ExprKind::Unreachable
            | ExprKind::TryReason
            | ExprKind::TryStacktrace { .. }
            | ExprKind::CaseValue { .. }
            | ExprKind::ActorSelf
            | ExprKind::ActorYield
            | ExprKind::TlsProviderReady
            | ExprKind::ActorGroupLeader { .. }
            | ExprKind::ActorList { .. }
            | ExprKind::ActorMakeRef
            | ExprKind::ActorAlias(None)
            | ExprKind::UniqueInteger(None)
            | ExprKind::ActorCallback
            | ExprKind::GenServerInput(_)
            | ExprKind::GenServerFailure
            | ExprKind::GenServerStopValue { .. }
            | ExprKind::SupervisorArgument(_)
            | ExprKind::SupervisorStart(_)
            | ExprKind::ApplicationStart(_)
            | ExprKind::ApplicationStop { .. }
            | ExprKind::ApplicationProcessOwner { value: None, .. }
            | ExprKind::EnvTransition { .. }
            | ExprKind::EnvironmentArgument { .. }
            | ExprKind::EnvironmentSuspend(_)
            | ExprKind::ActorMessage
            | ExprKind::ForeignCallback
            | ExprKind::ForeignCallbackArg(_)
            | ExprKind::ForeignResource
            | ExprKind::EtfCallback
            | ExprKind::EtfInput(_)
            | ExprKind::RegexReplacement
            | ExprKind::RegexReplacementCapture(_)
            | ExprKind::Argv
            | ExprKind::PersistentTermErase(_)
            | ExprKind::EnvValue
            | ExprKind::RandomUniform
            | ExprKind::ForItem { .. }
            | ExprKind::ForSource { .. }
            | ExprKind::EnumerableField { .. }
            | ExprKind::StreamField(_)
            | ExprKind::ForAccumulator
            | ExprKind::MapUpdateInput(_)
            | ExprKind::ListMyersInput(_)
            | ExprKind::CustomInspectInput
            | ExprKind::CustomInspectLimit
            | ExprKind::CollectorValue(_)
            | ExprKind::ForTakeResult
            | ExprKind::BitOffset(_)
            | ExprKind::Map(_)
            | ExprKind::Cond(_)
            | ExprKind::BifArgumentError {
                details: BifArgumentDetails::Literal(_),
                ..
            }
            | ExprKind::EmptyEnumeration(_)
            | ExprKind::Struct(_) => (&[], &[], None),
        };
        let entries = match &self.kind {
            ExprKind::Map(entries) | ExprKind::Cond(entries) => entries.as_slice(),
            _ => &[],
        };
        let segments = match &self.kind {
            ExprKind::BitBuild(segments) => segments.as_slice(),
            _ => &[],
        };
        let fields = match &self.kind {
            ExprKind::Struct(fields) => fields.as_slice(),
            _ => &[],
        };
        let clauses = match &self.kind {
            ExprKind::Case { clauses, .. } => clauses.as_slice(),
            _ => &[],
        };
        let rescues = match &self.kind {
            ExprKind::TryHandle { rescues, .. } => rescues.as_slice(),
            _ => &[],
        };
        let catches = match &self.kind {
            ExprKind::TryHandle { caught, .. } => caught.as_slice(),
            _ => &[],
        };
        let collector = match &self.kind {
            ExprKind::ForCustomCollect { collector, .. } => Some(collector),
            _ => None,
        };
        let offsets = match &self.kind {
            ExprKind::Regex { run: Some(run), .. } => run.offsets.as_slice(),
            ExprKind::RegexRawRun { settings, .. } => settings.run.offsets.as_slice(),
            _ => &[],
        };
        let supervised = match &self.kind {
            ExprKind::SupervisorStart(plan) => plan.children.as_slice(),
            _ => &[],
        };
        let supervisor_init = match &self.kind {
            ExprKind::SupervisorStart(plan) => plan.initialize.as_ref(),
            _ => None,
        };
        let supervisor_name = match &self.kind {
            ExprKind::SupervisorStart(plan) => plan.name.as_ref(),
            _ => None,
        };
        let applications = match &self.kind {
            ExprKind::ApplicationStart(plan) => plan.applications.as_slice(),
            _ => &[],
        };
        let directory = match &self.kind {
            ExprKind::GenServerStart(plan) => plan.options.directory.as_deref(),
            _ => None,
        };
        let multi_nodes = match &self.kind {
            ExprKind::GenServerRequest(request) => request
                .multi
                .as_ref()
                .and_then(|multi| multi.nodes.as_ref()),
            _ => None,
        };
        let startup_timeout = match &self.kind {
            ExprKind::GenServerStart(plan) => plan.options.timeout.as_ref(),
            _ => None,
        };
        let callbacks = match &self.kind {
            ExprKind::GenServerStart(plan) => plan.callbacks.as_slice(),
            _ => &[],
        };
        let termination = match &self.kind {
            ExprKind::GenServerStart(plan) => {
                [plan.terminate.as_ref(), plan.report_policy.as_ref()]
            }
            _ => [None, None],
        };
        let events = match &self.kind {
            ExprKind::GenServerStart(plan) => plan.actions.as_ref(),
            _ => None,
        };
        let server_failure = match &self.kind {
            ExprKind::GenServerRequest(request) if request.multi.is_none() => {
                request.call.as_ref().map(|call| &call.failure)
            }
            _ => None,
        };
        let environment_failures = match &self.kind {
            ExprKind::EnvironmentCall(call) => call.failures.as_deref(),
            _ => None,
        };
        let stop_check = match &self.kind {
            ExprKind::GenServerRequest(request) => request
                .call
                .as_ref()
                .and_then(|call| call.matches_stop.as_ref()),
            _ => None,
        };
        let nested_diff = match &self.kind {
            ExprKind::ListMyers {
                nested: Some(diff), ..
            } => diff.computation.as_ref(),
            _ => None,
        };
        let environment_options = match &self.kind {
            ExprKind::EnvironmentCall(call) => {
                [call.deadline.expression(), call.persistence.as_deref()]
            }
            _ => [None, None],
        };
        left.iter()
            .chain(right)
            .chain(default)
            .chain(nested_diff)
            .chain(startup_timeout)
            .chain(multi_nodes)
            .chain(
                directory
                    .into_iter()
                    .flat_map(|d| [&d.probe, &d.claim, &d.release]),
            )
            .chain(callbacks.iter().map(|callback| &callback.invocation))
            .chain(termination.into_iter().flatten())
            .chain(
                events
                    .into_iter()
                    .flat_map(|events| events.continued.iter().chain(events.received.iter()))
                    .map(|event| &event.invocation),
            )
            .chain(server_failure)
            .chain(
                environment_failures
                    .into_iter()
                    .flat_map(EnvironmentFailures::expressions),
            )
            .chain(environment_options.into_iter().flatten())
            .chain(stop_check)
            .chain(offsets)
            .chain(
                supervised
                    .iter()
                    .chain(
                        applications
                            .iter()
                            .filter_map(|app| app.callback.as_ref().map(|callback| &callback.tree)),
                    )
                    .flat_map(|child| child.arguments.iter().chain([&child.start])),
            )
            .chain(
                applications
                    .iter()
                    .filter_map(|app| app.callback.as_ref())
                    .flat_map(|callback| &callback.shutdown)
                    .flat_map(|state| state.prepare.iter().chain(&state.stop)),
            )
            .chain(
                supervisor_init
                    .into_iter()
                    .flat_map(|init| [&init.argument, &init.call]),
            )
            .chain(supervisor_name)
            .chain(entries.iter().flat_map(|(key, value)| [key, value]))
            .chain(fields.iter().map(|(_, value)| value))
            .chain(rescues.iter().map(|rescue| &rescue.body))
            .chain(catches.iter().map(|(_, handler)| handler.as_ref()))
            .chain(collector.into_iter().flat_map(|collector| {
                [
                    collector.into.as_ref(),
                    collector.done.as_ref(),
                    collector.halt.as_ref(),
                ]
                .into_iter()
                .chain(collector.append.iter().map(|(_, append)| append.as_ref()))
            }))
            .chain(segments.iter().flat_map(|segment| {
                std::iter::once(&segment.value)
                    .chain(segment.kind.width().and_then(BitWidth::expression))
            }))
            .chain(clauses.iter().flat_map(|clause| {
                clause
                    .checks
                    .iter()
                    .flat_map(MatchCheck::expressions)
                    .chain(clause.bindings.iter().map(|(_, value)| value))
                    .chain(&clause.guards)
                    .chain([&clause.body])
            }))
    }

    pub fn walk<'a>(&'a self, visit: &mut impl FnMut(&'a Self)) {
        visit(self);
        for child in self.children() {
            child.walk(visit);
        }
    }

    /// The index of a block's item in tail position: its last item, or,
    /// when the block ends in `Unreachable`, the call before it. A call to
    /// a function that always raises is followed by `Unreachable`
    /// (`raising_call`), and is still the tail call BEAM makes, which leaves
    /// no frame for its caller. Any other item before `Unreachable` stood
    /// before source code that never runs (never_returns.rs).
    pub fn block_tail(items: &[Self]) -> Option<usize> {
        match items {
            [] => None,
            [.., call, last]
                if matches!(last.kind, ExprKind::Unreachable)
                    && matches!(call.kind, ExprKind::Call(..) | ExprKind::TailCall { .. }) =>
            {
                Some(items.len() - 2)
            }
            _ => Some(items.len() - 1),
        }
    }

    pub fn diverges(&self) -> bool {
        self.ends_without_value(&|_| false)
    }

    /// Whether every path leaves without a value, or ends in an expression
    /// for which `leaves` holds.
    pub fn ends_without_value(&self, leaves: &impl Fn(&Self) -> bool) -> bool {
        let ends = |expr: &Self| expr.ends_without_value(leaves);
        match &self.kind {
            ExprKind::ActorHibernate { .. }
            | ExprKind::BadBoolean { .. }
            | ExprKind::ErlangRaise { .. }
            | ExprKind::ErlangAtomRaise { .. }
            | ExprKind::ErlangMatchRaise { .. }
            | ExprKind::RaiseKeyError { .. }
            | ExprKind::RaiseException { .. }
            | ExprKind::BifArgumentError { .. }
            | ExprKind::EmptyEnumeration(_)
            | ExprKind::BadMap { .. }
            | ExprKind::BadArity { .. }
            | ExprKind::UndefinedMfa { .. }
            | ExprKind::UndefinedExternalCall { .. }
            | ExprKind::BadFunction(_)
            | ExprKind::TailCall { .. }
            | ExprKind::Raise(..)
            | ExprKind::Transfer(..)
            | ExprKind::Unreachable => true,
            ExprKind::MapField { members, .. } => members
                .iter()
                .all(|member| matches!(member, DotFieldAccess::Missing | DotFieldAccess::BadMap)),
            ExprKind::Block(items) => items.last().is_some_and(ends),
            ExprKind::ActorWait { after, .. } | ExprKind::NativeWait { after, .. } => {
                ends(after) || leaves(self)
            }
            ExprKind::ActorReceive { matcher, after, .. } => {
                let has_matching_clauses = matches!(
                    &matcher.kind,
                    ExprKind::Case { clauses, .. } if !clauses.is_empty()
                );
                // A later inference pass may discover a message that matches an arm.
                ends(matcher)
                    && after.as_ref().map_or_else(
                        || has_matching_clauses || leaves(self),
                        |(_, body)| ends(body),
                    )
            }
            ExprKind::Case { clauses, .. } => clauses.iter().all(|clause| ends(&clause.body)),
            ExprKind::Cond(clauses) => clauses.iter().all(|(_, body)| ends(body)),
            ExprKind::TryAfter {
                body,
                cleanup,
                on_error,
            } => ends(body) || !on_error && ends(cleanup),
            ExprKind::TryHandle {
                success,
                rescues,
                caught,
                ..
            } => {
                success.as_deref().is_none_or(ends)
                    && rescues.iter().all(|rescue| ends(&rescue.body))
                    && caught.iter().all(|(_, handler)| ends(handler))
            }
            _ => leaves(self),
        }
    }
}

pub enum Projection {
    TupleElement(usize),
    ActorTupleElement { index: usize, arguments: Type },
    StructField(String),
}

pub enum DotFieldAccess {
    Struct,
    Map {
        field: MapFieldAccess,
        present: bool,
    },
    Missing,
    BadMap,
}

pub struct DotFieldFailure {
    pub map: Type,
    pub pair: Type,
}

pub struct RescueHandler {
    /// A normalized raw reason selected through an ErlangError clause.
    pub raw_only: bool,
    pub classes: Option<Vec<String>>,
    pub binding: Option<RescueBinding>,
    pub body: TypedExpr,
}

pub struct RescueBinding {
    /// When the handler also binds explicitly raised structs, build a
    /// native exception at its own type before injecting it into ty.
    pub mixed_native: Option<Type>,
    pub version: u32,
    pub ty: Type,
    pub message: RescueMessage,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum ChardataMode {
    Io,
    Binary,
    Charlist,
}

/// Only a source callback becomes a reached function. Built-in messages
/// read a field of the saved exception when its report is requested.
pub enum RaisedMessage {
    Callback(FunctionId, Type),
    Builtin(BuiltinMessage),
    #[cfg(feature = "independent")]
    Predicate {
        message: usize,
        code: String,
        argument: Option<(usize, Type)>,
    },
    #[cfg(feature = "independent")]
    Comparison {
        message: usize,
        code: String,
        left: (usize, Type),
        right: (usize, Type),
    },
    #[cfg(feature = "independent")]
    Mailbox {
        assertion: String,
        message: usize,
        context: usize,
        item: Option<Type>,
        pattern: String,
    },
}

/// Field positions are resolved separately for each concrete layout.
#[derive(Clone, Copy)]
pub enum BuiltinMessage {
    BinaryField(usize),
    Assertion(usize),
    #[cfg(feature = "independent")]
    CaughtAssertion,
    UndefinedFunction([usize; 4], Type),
    Protocol {
        protocol: usize,
        description: usize,
        value: (usize, Type),
        kind: &'static str,
    },
    MatchField(MatchException, usize, Type),
    CondClause,
    Erlang {
        original: (usize, Type),
        reason: (usize, Type),
    },
    BadBoolean {
        operator: usize,
        term: (usize, Type),
    },
}

pub enum RescueMessage {
    EmptyEnumeration,
    /// A struct raised with erlang:error/1, bound as it was raised.
    ExceptionStruct,
    Raised,
    Arithmetic,
    Argument,
    UnicodeConversion {
        binary: Option<Type>,
        charlist: Option<Type>,
        includes_raised: bool,
    },
    SystemLimit,
    RegexCompile,
    MatchException(Type),
    KeyError {
        key: Type,
        term: Type,
        update_keys: Option<Type>,
        missing_pairs: Option<Type>,
        /// The native KeyError's layout, which is the binding's type unless
        /// the body also raises KeyError structs.
        native: Type,
        includes_raised: bool,
    },
    BadBoolean(Type),
    Erlang(Type),
    BadArity {
        term: Type,
        function: Type,
        args: Type,
    },
    CondClause,
    FunctionClause {
        native: Type,
        includes_raised: bool,
    },
    UndefinedFunction,
    EnumerableAtom,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum OutputChannel {
    Stdout,
    Stderr,
}

impl OutputChannel {
    pub fn name(self) -> &'static str {
        self.capability().name()
    }

    fn capability(self) -> Capability {
        match self {
            Self::Stdout => Capability::STDOUT,
            Self::Stderr => Capability::STDERR,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TransferKind {
    Throw,
    Exit,
}

pub enum CatchReason {
    Transfer(TransferKind),
    Error(CatchErrorLayout),
}

pub struct CatchErrorLayout {
    pub reason: Type,
    pub variants: Vec<(RawErrorKind, Type)>,
    forwards: bool,
}

/// The exceptions, other than an ArgumentError, that native code raises for a
/// library function. Each has only a message.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum LibraryException {
    EmptyEnumeration,
    RegexCompile,
    /// A match that reached a limit of its regex.
    RegexLimit,
}

impl LibraryException {
    pub fn class(self) -> &'static str {
        match self {
            Self::EmptyEnumeration => "Enum.EmptyError",
            Self::RegexCompile => "Regex.CompileError",
            Self::RegexLimit => "SystemLimitError",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum RawErrorKind<T = Type> {
    Raised(RaiseKind),
    UnicodeConversion(ChardataMode),
    EnumerableAtom,
    Library(LibraryException),
    /// An exception struct passed to erlang:error/1, caught as the struct.
    RaisedStruct(T),
    Match(MatchException, T),
    BadBoolean(T),
    /// An erlang:error/1 reason, caught as the term itself.
    Term(T),
}

impl<T> RawErrorKind<T> {
    fn map<U>(self, convert: impl FnOnce(T) -> U) -> RawErrorKind<U> {
        match self {
            Self::Raised(kind) => RawErrorKind::Raised(kind),
            Self::UnicodeConversion(mode) => RawErrorKind::UnicodeConversion(mode),
            Self::EnumerableAtom => RawErrorKind::EnumerableAtom,
            Self::Library(exception) => RawErrorKind::Library(exception),
            Self::RaisedStruct(term) => RawErrorKind::RaisedStruct(convert(term)),
            Self::Match(exception, term) => RawErrorKind::Match(exception, convert(term)),
            Self::BadBoolean(term) => RawErrorKind::BadBoolean(convert(term)),
            Self::Term(term) => RawErrorKind::Term(convert(term)),
        }
    }
}

/// The System environment variable lookups with native adapters. They are
/// typed more precisely than the library definitions, whose
/// `case :os.getenv(...)` cannot narrow away the `false` atom.
/// Clocks exposed through Erlang and Elixir.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Clock {
    Monotonic,
    System,
    Offset,
    OperatingSystem,
}

/// Parts per second of the native time unit, which is the nanosecond, as on
/// BEAM under Linux.
pub const NATIVE_TIME_PARTS: i64 = 1_000_000_000;

/// Where a time unit's parts per second come from: known when the program
/// is built, or looked up at run time from an operand that is an atom or an
/// integer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnitSource {
    Parts(i64),
    Operand(usize),
}

/// The parts per second a literal time unit names, as erlang's time
/// functions accept them, `Some(None)` for an invalid one, and `None` for a
/// unit that is not a literal.
pub fn time_unit_parts(unit: &ExprKind) -> Option<Option<i64>> {
    match unit {
        ExprKind::Atom(name) => Some(match name.as_str() {
            "second" | "seconds" => Some(1),
            "millisecond" | "milli_seconds" => Some(1_000),
            "microsecond" | "micro_seconds" => Some(1_000_000),
            "nanosecond" | "nano_seconds" | "native" | "perf_counter" => Some(NATIVE_TIME_PARTS),
            _ => None,
        }),
        ExprKind::Integer(parts) => Some((*parts > 0).then_some(*parts)),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SystemEnvOp {
    Get,
    GetDefault,
    Fetch,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum RaiseKind {
    Runtime,
    ExplicitRuntime,
    Argument,
}

pub enum SpawnSignal {
    Down(Type),
    Exit(Type),
}

pub struct ActorSpawnSettings {
    pub option_list: TypedExpr,
    pub pid: Type,
    pub monitored: Type,
    pub down: Type,
    pub exit: Type,
    pub monitor: Option<bool>,
    pub options_position: usize,
}

pub struct ForeignInvocation {
    pub index: usize,
    pub body: TypedExpr,
}

pub struct InspectionDispatch {
    pub site: usize,
    pub calls: Vec<TypedExpr>,
}

fn has_iso_calendar_inspection(module: &str, values: &[(&String, TypedExpr)]) -> bool {
    if !matches!(
        module,
        "Elixir.Date" | "Elixir.Time" | "Elixir.NaiveDateTime" | "Elixir.DateTime"
    ) {
        return false;
    }
    let field = |name| {
        values
            .iter()
            .rfind(|(field, _)| field.as_str() == name)
            .map(|(_, value)| &value.kind)
    };
    if !matches!(field("calendar"), Some(ExprKind::Atom(calendar)) if calendar == "Elixir.Calendar.ISO")
    {
        return false;
    }
    if module == "Elixir.Date" {
        return true;
    }
    if module == "Elixir.DateTime" {
        let (
            Some(ExprKind::Binary(zone)),
            Some(ExprKind::Integer(utc)),
            Some(ExprKind::Integer(standard)),
        ) = (field("time_zone"), field("utc_offset"), field("std_offset"))
        else {
            return false;
        };
        let supported_offset = if zone.as_slice() == b"Etc/UTC" {
            *utc == 0 && *standard == 0
        } else {
            utc % 60 == 0 && standard % 60 == 0 && utc.checked_add(*standard).is_some()
        };
        if !supported_offset {
            return false;
        }
    }

    let Some(ExprKind::Tuple(microsecond)) = field("microsecond") else {
        return false;
    };
    let [value, precision] = microsecond.as_slice() else {
        return false;
    };
    matches!(
        (
            field("hour"),
            field("minute"),
            field("second"),
            &value.kind,
            &precision.kind
        ),
        (
            Some(ExprKind::Integer(0..=23)),
            Some(ExprKind::Integer(0..=59)),
            Some(ExprKind::Integer(0..=59)),
            ExprKind::Integer(0..=999_999),
            ExprKind::Integer(0..=6),
        )
    )
}

pub enum ExprKind {
    PortableTermHash {
        term: Box<TypedExpr>,
        range: Option<Box<TypedExpr>>,
    },
    RegistryLockIdentity(Box<TypedExpr>),
    RegexVersion {
        elixir: bool,
    },
    Ets(EtsCall),
    GlobalName(GlobalName, Vec<TypedExpr>, Type),
    UndefinedMfa {
        module: String,
        function: String,
        arguments: Box<TypedExpr>,
    },
    UndefinedExternalCall {
        module: Box<TypedExpr>,
        function: String,
        arity: usize,
    },
    ProcessInfo(ProcessInfoCall),
    UniqueInteger(Option<Box<TypedExpr>>),
    SystemInfo(SystemInfoCall),
    LocalNodes(Box<TypedExpr>),
    Iodata {
        value: Box<TypedExpr>,
        operation: IodataOperation,
    },
    ForeignCall {
        prototype: Prototype,
        library: Option<Box<TypedExpr>>,
        arguments: Vec<TypedExpr>,
        callback: Option<Box<ForeignInvocation>>,
    },
    ForeignScope {
        acquire: Prototype,
        release: Prototype,
        arguments: Vec<TypedExpr>,
        callback: Box<TypedExpr>,
        body: Box<TypedExpr>,
    },
    ForeignCallback,
    ForeignCallbackArg(usize),
    ForeignResource,
    EtfCallback,
    EtfInput(EtfPayload),
    Filename(Filename, Vec<TypedExpr>),
    EtfServe {
        callback: Box<TypedExpr>,
        body: Box<TypedExpr>,
        payload: EtfPayload,
        atoms: Vec<String>,
        schema: Option<EtfSchema>,
    },
    ActorSelf,
    ActorYield,
    TlsProviderReady,
    ActorGroupLeader {
        kernel: bool,
    },
    ActorIoInputDevice {
        value: Box<TypedExpr>,
        pid: Type,
    },
    ActorSetGroupLeader {
        first: Box<TypedExpr>,
        second: Box<TypedExpr>,
        elixir: bool,
        pid: Type,
    },
    Tcp(TcpCall),
    FileHandle(FileHandleCall),
    Udp(UdpCall),
    Inet(InetCall),
    InetText(InetTextCall),
    SocketOptions(SocketOptionsCall),
    /// The name of the system, without its domain.
    HostName,
    SendFile(SendFileCall),
    DecodePacket(Box<DecodePacketCall>),
    ActorMakeRef,
    ActorIdentityText(ActorIdentityKind, Box<TypedExpr>),
    ActorAlias(Option<Box<TypedExpr>>),
    ActorUnalias {
        reference: Box<TypedExpr>,
    },
    ActorAlive(Box<TypedExpr>),
    ActorRegister {
        pid: Box<TypedExpr>,
        name: Box<TypedExpr>,
        direct: bool,
    },
    ActorUnregister(Box<TypedExpr>),
    ActorWhereis {
        name: Box<TypedExpr>,
        pid: Type,
        direct: bool,
    },
    ActorList {
        names: bool,
    },
    ActorMonitor {
        target: Box<TypedExpr>,
        options: Option<Box<TypedExpr>>,
        named_subject: Option<Type>,
        message: Type,
    },
    ActorDemonitor {
        reference: Box<TypedExpr>,
        flush: bool,
        info: bool,
    },
    ActorTimer(TimerCall),
    ActorLink {
        pid: Box<TypedExpr>,
        message: Option<Type>,
    },
    ActorHibernate {
        callback: Box<TypedExpr>,
        body: Box<TypedExpr>,
    },
    ActorSaveCalls(Box<[TypedExpr; 3]>),
    ActorTrapExit(Box<TypedExpr>),
    ActorExitSignal {
        pid: Box<TypedExpr>,
        reason: Box<TypedExpr>,
        message: Type,
    },
    ActorCallback,
    SupervisorArgument(usize),
    SupervisorStart(Box<SupervisorPlan>),
    ApplicationStart(Box<ApplicationPlan>),
    ApplicationStop {
        app: String,
        not_started: Type,
    },
    ApplicationProcessOwner {
        value: Option<Box<TypedExpr>>,
        found: Type,
    },
    GenServerStart(Box<GenServerStartPlan>),
    GenServerRequest(Box<ServerRequest>),
    GenServerReply(Box<ServerReply>),
    GenServerInput(usize),
    GenServerFailure,
    GenServerStopValue {
        actual: bool,
    },
    ActorMessage,
    ActorReceive {
        matcher: Box<TypedExpr>,
        after: Option<(Box<TypedExpr>, Box<TypedExpr>)>,
        timeout_failure: Option<Span>,
    },
    ActorSpawn {
        callback: Box<TypedExpr>,
        body: Box<TypedExpr>,
        signal: Option<SpawnSignal>,
        entry: Option<Box<spawn::Entry>>,
        settings: Option<Box<ActorSpawnSettings>>,
    },
    ActorSend {
        pid: Box<TypedExpr>,
        value: Box<TypedExpr>,
        options: Option<Box<TypedExpr>>,
    },
    ActorWait {
        timeout: Box<TypedExpr>,
        after: Box<TypedExpr>,
        timeout_failure: Option<Span>,
    },
    /// A receive without clauses in a native program, which is one process
    /// with a mailbox nothing can fill: it waits, then runs `after`.
    NativeWait {
        timeout: Box<TypedExpr>,
        after: Box<TypedExpr>,
    },
    FunctionRef,
    FunctionArity(Box<TypedExpr>, Vec<i64>),
    HasFunctionArity(Box<TypedExpr>, Box<TypedExpr>),
    BadArity {
        function: String,
        arity: usize,
        arguments: Box<TypedExpr>,
        term: Option<Type>,
    },
    BadFunction(Box<TypedExpr>),
    ListMember(Box<TypedExpr>, Box<TypedExpr>),
    ListImproper(Box<TypedExpr>),
    ListIntegerKeySort(Box<TypedExpr>),
    StrictFloat(StrictFloatOperation, Box<TypedExpr>),
    ListAtomParse {
        value: Box<TypedExpr>,
        existing: bool,
    },
    BinaryAtom(BinaryAtomCall),
    ListDedup {
        value: Box<TypedExpr>,
        domain: ListDomain,
        element: Option<Type>,
    },
    ListWrap {
        value: Box<TypedExpr>,
        results: Vec<Type>,
    },
    ListPredicate {
        operation: ListPredicate,
        source: Box<TypedExpr>,
        predicate: Box<TypedExpr>,
        domain: ListDomain,
    },
    TryAfter {
        body: Box<TypedExpr>,
        cleanup: Box<TypedExpr>,
        on_error: bool,
    },
    TryHandle {
        body: Box<TypedExpr>,
        success: Option<Box<TypedExpr>>,
        rescues: Vec<RescueHandler>,
        caught: Vec<(CatchReason, Box<TypedExpr>)>,
    },
    TryValue,
    /// After a call to a function whose body always raises: never runs.
    Unreachable,
    ExceptionMessage {
        exception: Box<TypedExpr>,
        call: Box<TypedExpr>,
    },
    MapUpdateInput(map_update::Input),
    MapUpdateSame {
        arguments: Box<[TypedExpr; 4]>,
        update: Box<TypedExpr>,
        missing: Box<TypedExpr>,
        path_len: usize,
    },
    TryReason,
    TryStacktrace {
        stop_before: Option<String>,
    },
    Raise(RaiseKind, Box<TypedExpr>, Option<FunctionId>),
    Transfer(TransferKind, Box<TypedExpr>, Option<RaiseOrigin>),
    Binary(Vec<u8>),
    RegexProgram {
        source: Vec<u8>,
        options: Vec<RegexOption>,
        exported: bool,
    },
    RegexCompile {
        source: Box<TypedExpr>,
        options: Vec<RegexOption>,
        terms: Option<Box<TypedExpr>>,
        result: Option<RegexCompileResult>,
    },
    Regex {
        left: Box<TypedExpr>,
        right: Box<TypedExpr>,
        call: RegexCall,
        run: Option<RegexRun>,
    },
    RegexNames(Box<TypedExpr>),
    RegexProgramLoaded(Box<TypedExpr>),
    RegexProgramImport(Box<TypedExpr>),
    RegexJit(Box<TypedExpr>, Option<RegexCompileResult>),
    RegexRawRun {
        operands: Box<[TypedExpr; 2]>,
        settings: Box<regex_raw::RawRegexRun>,
    },
    RegexEscape(Box<TypedExpr>),
    RegexReplace {
        arguments: Box<[TypedExpr; 3]>,
        callback: Option<(usize, Box<TypedExpr>)>,
        global: bool,
    },
    RegexReplacement,
    RegexReplacementCapture(usize),
    Bitstring {
        bytes: Vec<u8>,
        bits: usize,
    },
    BitBuild(Vec<BitPart>),
    StringToCharlist(Box<TypedExpr>),
    /// os:getenv/1: the value as a charlist of this list type, or false.
    OsGetenv {
        name: Box<TypedExpr>,
        default: Option<Box<TypedExpr>>,
        value: Type,
    },
    FindExecutable {
        name: Box<TypedExpr>,
        path: Option<Box<TypedExpr>>,
        characters: Type,
    },
    WorkingDirectory(WorkingDirectory),
    FilesystemMutation {
        operation: FilesystemMutation,
        path: Box<TypedExpr>,
        error: Type,
    },
    WriteBinaryFile {
        operands: Box<[TypedExpr; 4]>,
        error: Type,
    },
    CopyFile {
        paths: Box<[TypedExpr; 2]>,
        limit: Option<Box<TypedExpr>>,
        ok: Type,
        error: Type,
    },
    FileTypeInfo {
        follow: bool,
        path: Box<TypedExpr>,
        options: Option<Box<TypedExpr>>,
        ok: Type,
        error: Type,
    },
    FileInfo(FileInfoCall),
    ReadFileLink {
        path: Box<TypedExpr>,
        ok: Type,
        error: Type,
    },
    WildcardFiles(WildcardCall),
    SafeRelativePath {
        paths: Box<[TypedExpr; 2]>,
        charlist: Type,
    },
    FilesystemPairOperation {
        paths: Box<[TypedExpr; 2]>,
        operation: FilesystemPairOperation,
        error: Type,
    },
    ListDirectory {
        path: Box<TypedExpr>,
        ok: Type,
        error: Type,
    },
    HomeDirectory {
        query: HomeDirectory,
        found: Type,
    },
    ReadFile {
        path: Box<TypedExpr>,
        options: Option<Box<TypedExpr>>,
        ok: Type,
        error: Type,
    },
    StdioIsTerminal(&'static str),
    StandardInput {
        prompt: Box<TypedExpr>,
        count: Option<Box<TypedExpr>>,
        error: Type,
        translation_error: Option<Type>,
        asynchronous: bool,
    },
    OsEnvironmentList(bool),
    /// erlang:float_to_binary/1's text of a float: 20 digits after the
    /// point in scientific notation.
    FloatScientific(Box<TypedExpr>),
    /// The clock's time in `unit`, or in the native unit. A unit looked up
    /// at run time is the only operand.
    ClockTime {
        clock: Clock,
        unit: Option<UnitSource>,
        operands: Vec<TypedExpr>,
        origin: Option<FunctionId>,
    },
    DeprecatedTimeUnit {
        unit: time_units::DeprecatedTimeUnit,
        caller: Box<TypedExpr>,
    },
    /// erlang:convert_time_unit/3, rounded down. The time is the first
    /// operand, followed by any unit looked up at run time.
    ConvertTimeUnit {
        operands: Vec<TypedExpr>,
        from: UnitSource,
        to: UnitSource,
        origin: Option<FunctionId>,
    },
    /// System.get_env/1,2 or System.fetch_env/1. `found` is the type of a
    /// present result: a binary, or {:ok, binary} for fetch_env/1.
    SystemEnv {
        op: SystemEnvOp,
        name: Box<TypedExpr>,
        default: Option<Box<TypedExpr>>,
        found: Type,
    },
    SplitWords(Box<TypedExpr>),
    AtomWords(Box<TypedExpr>),
    StringMatch(StringMatch, Box<TypedExpr>, Box<TypedExpr>),
    ReplacePrefix {
        subject: Box<TypedExpr>,
        prefix: Box<TypedExpr>,
        replacement: Box<TypedExpr>,
    },
    SplitPattern {
        text: Box<TypedExpr>,
        pattern: Box<TypedExpr>,
        options: StringSplitSettings,
        empty_pattern: bool,
    },
    RegexSplit {
        text: Box<TypedExpr>,
        regex: Box<TypedExpr>,
        options: RegexSplitOptions,
        regex_first: bool,
    },
    TrimWhitespace(TrimOp, Box<TypedExpr>),
    StringCase {
        value: Box<TypedExpr>,
        transform: StringCaseTransform,
        mode: StringCaseMode,
    },
    TrimPattern(TrimOp, Box<TypedExpr>, Box<TypedExpr>),
    ListAccess(ListAccess, Box<TypedExpr>),
    StringChars(Box<TypedExpr>),
    AtomSpelling(AtomSpelling, Box<TypedExpr>),
    MfaText {
        module: Box<TypedExpr>,
        function: Box<TypedExpr>,
        suffix: Box<TypedExpr>,
    },
    AtomToBinary {
        /// The built-in that a failure names: atom_to_binary or atom_to_list.
        function: &'static str,
        value: Box<TypedExpr>,
        actor_arguments: Option<Type>,
    },
    FloatParse {
        value: Box<TypedExpr>,
        parsed: Type,
    },
    RoundFloat(Box<TypedExpr>),
    Grapheme(GraphemeOp, Box<TypedExpr>),
    StringUtf8 {
        operation: StringUtf8Operation,
        arguments: Vec<TypedExpr>,
    },
    UnicodeCodepoint {
        value: Box<TypedExpr>,
        empty: Type,
        found: Type,
        error: Type,
    },
    FlatUnicodeCodepoint(FlatCodepointCall),
    ImproperUnicodeCodepoint(ImproperCodepointCall),
    NestedUnicodeCodepoint(NestedCodepointCall),
    NestedUnicodeGrapheme(NestedGraphemeCall),
    ErlangStringLength(GraphemeLengthCall),
    UnicodeTitlecase {
        value: Box<TypedExpr>,
        error: Type,
    },
    UnicodeListTitlecase(Box<TypedExpr>),
    CharlistGrapheme {
        value: Box<TypedExpr>,
        charlist: Type,
        item: Type,
        clustered: Type,
    },
    PosixCalendar(PosixCalendar, Box<TypedExpr>),
    UnicodeGrapheme {
        value: Box<TypedExpr>,
        charlist: Type,
        pair: Type,
        list: Type,
        error: Type,
    },
    CompileBinaryPattern(Box<TypedExpr>),
    BinaryPatternNeedles {
        tag: Box<TypedExpr>,
        reference: Box<TypedExpr>,
        reference_type: Type,
    },
    BinaryMatch(Box<BinaryMatchCall>),
    UnicodeNormalization {
        form: unicode_normalization::Form,
        value: Box<TypedExpr>,
        error_tuple: Type,
    },
    UnicodeConversion(Box<UnicodeConversionCall>),
    StringMyersDifference(Box<TypedExpr>, Box<TypedExpr>),
    JaroSimilarity {
        left: Box<TypedExpr>,
        right: Box<TypedExpr>,
        public: bool,
        error: Type,
    },
    GraphemeRange {
        operation: GraphemeRange,
        text: Box<TypedExpr>,
        index: Box<TypedExpr>,
        count: Option<Box<TypedExpr>>,
    },
    ChardataToBinary {
        value: Box<TypedExpr>,
        mode: ChardataMode,
    },
    Atom(String),
    Integer(i64),
    TailCall {
        target: FunctionId,
        args: Vec<TypedExpr>,
        mechanism: TailMechanism,
    },
    LargeInteger(String),
    Float(u64),
    IntegerUnary(Unary, Box<TypedExpr>),
    IntegerBinary(BinaryOp, Box<TypedExpr>, Box<TypedExpr>),
    FloatUnary(Unary, Box<TypedExpr>),
    Math(MathCall, Vec<TypedExpr>),
    FloatBinary(FloatOp, Box<TypedExpr>, Box<TypedExpr>),
    IntegerRadix {
        operation: RadixOp,
        value: Box<TypedExpr>,
        radix: Option<Box<TypedExpr>>,
    },
    IntegerPrefix {
        value: Box<TypedExpr>,
        radix: Option<Box<TypedExpr>>,
        parsed: Type,
    },
    Compare(Comparison, Box<TypedExpr>, Box<TypedExpr>),
    MapKeyOrder(Box<TypedExpr>, Box<TypedExpr>),
    Extremum(Comparison, Box<TypedExpr>, Box<TypedExpr>),
    TypePredicate(TypePredicate, Box<TypedExpr>),
    ShortBoolean(BooleanOp, Box<TypedExpr>, Box<TypedExpr>),
    StrictBoolean(StrictBoolean, Box<TypedExpr>, Box<TypedExpr>),
    BooleanNot(Box<TypedExpr>),
    /// Runs an expression and leaves an atom in the place of its value.
    Discard(Box<TypedExpr>),
    BadBoolean {
        operation: Box<TypedExpr>,
        value: Box<TypedExpr>,
        origin: Option<RaiseOrigin>,
    },
    /// A built-in function's badarg, reported with these argument lines.
    BifArgumentError {
        details: BifArgumentDetails,
        origin: Option<FunctionId>,
    },
    EmptyEnumeration(EmptyEnumeration),
    /// erlang:error/1 with a reason the native runtime can report.
    ErlangRaise {
        reason: Box<TypedExpr>,
        origin: Option<RaiseOrigin>,
    },
    ErlangAtomRaise {
        reason: Box<TypedExpr>,
        origin: RaiseOrigin,
    },
    ErlangMatchRaise {
        exception: MatchException,
        value: Box<TypedExpr>,
        origin: Option<RaiseOrigin>,
    },
    /// erlang:error/1 with a KeyError struct. In actor builds, `origin`
    /// locates the raise for the exit reason's stack.
    RaiseKeyError {
        exception: Box<TypedExpr>,
        origin: Option<RaiseOrigin>,
        error_info: bool,
    },
    /// The report reads the saved exception only after the raise.
    RaiseException {
        module: String,
        message: RaisedMessage,
        exception: Box<TypedExpr>,
        origin: Option<RaiseOrigin>,
        error_info: bool,
    },
    BadMap {
        value: Box<TypedExpr>,
        arguments: Box<TypedExpr>,
    },
    MapField {
        value: Box<TypedExpr>,
        name: String,
        members: Vec<DotFieldAccess>,
        missing: Option<DotFieldFailure>,
        bad_map: Option<Type>,
    },
    KeyExceptionMessage {
        exception: Box<TypedExpr>,
        key: (usize, Type),
        term: (usize, Type),
        message: (usize, Type),
    },
    Cond(Vec<(TypedExpr, TypedExpr)>),
    ForCollect {
        body: Box<TypedExpr>,
        seed: Option<Box<TypedExpr>>,
        element: Option<Type>,
        collection: ForCollection,
        unique: bool,
    },
    ForCustomCollect {
        body: Rc<TypedExpr>,
        collector: CustomCollector,
        unique: bool,
    },
    CollectorValue(CollectorValue),
    ForYield {
        value: Box<TypedExpr>,
        unique: bool,
    },
    ForTake {
        body: Box<TypedExpr>,
        amount: i64,
        element: Option<Type>,
    },
    ForTakeItem(Box<TypedExpr>),
    ForTakeResult,
    ForReduce {
        source: Box<TypedExpr>,
        initial: Box<TypedExpr>,
        body: Box<TypedExpr>,
        // A transforming completion returns body, with a separate loop layout.
        accumulator: Option<Type>,
    },
    StreamConsume {
        operation: StreamOperation,
        stream: Box<TypedExpr>,
        bound: Box<TypedExpr>,
        state: Type,
        next: Box<TypedExpr>,
    },
    ResourceConsume {
        operation: StreamOperation,
        mode: ResourceMode,
        stream: Box<TypedExpr>,
        bound: Box<TypedExpr>,
        state: Type,
        element: Option<Type>,
        hit: Option<Type>,
        callbacks: Box<[TypedExpr; 3]>,
    },
    ForUpdate {
        value: Box<TypedExpr>,
        destination: Type,
    },
    ForAccumulator,
    ForSource {
        plain_map: bool,
    },
    ForEnumerable {
        prepare: Box<TypedExpr>,
        body: Box<TypedExpr>,
    },
    EnumerableField {
        index: usize,
        prepared: Type,
    },
    StreamField(usize),
    ForLoop {
        source: Box<TypedExpr>,
        domain: ForDomain,
        body: Box<TypedExpr>,
    },
    ForFilter {
        condition: Box<TypedExpr>,
        body: Box<TypedExpr>,
    },
    ForItem {
        bit_frame: bool,
        preserve: bool,
    },
    Map(Vec<(TypedExpr, TypedExpr)>),
    MapGet {
        map: Box<TypedExpr>,
        key: Box<TypedExpr>,
        default: Option<Box<TypedExpr>>,
        known: Option<MapFieldAccess>,
        present: bool,
    },
    MapGetRequired {
        map: Box<TypedExpr>,
        key: Box<TypedExpr>,
        key_first: bool,
        layouts: Vec<Option<MapFieldAccess>>,
        missing: Option<Type>,
        bad_map: Option<Type>,
        actor_arguments: Option<Type>,
    },
    MapReplace(Box<map_replacement::MapReplacement>),
    ValidateStructResult(Box<struct_construction::ConstructorResult>),
    KeywordGet {
        list: Box<TypedExpr>,
        key: Box<TypedExpr>,
        default: Option<Box<TypedExpr>>,
        domain: ListDomain,
        element: Option<Type>,
        /// One decision per keyword tuple variant, in union order.
        /// Excluded entries cannot be converted to the result layout.
        possible: Option<Box<[bool]>>,
    },
    MapFetch {
        map: Box<TypedExpr>,
        key: Box<TypedExpr>,
        hit: Option<Type>,
        key_first: bool,
    },
    MapPut {
        map: Box<TypedExpr>,
        key: Box<TypedExpr>,
        value: Box<TypedExpr>,
        map_first: bool,
        require_present: bool,
    },
    MapHasKey {
        map: Box<TypedExpr>,
        key: Box<TypedExpr>,
        key_first: bool,
        raw_maps: bool,
        bad_map: Option<Type>,
        actor_arguments: Option<Type>,
    },
    MapSize {
        value: Box<TypedExpr>,
        bad_map: Option<Type>,
        actor_arguments: Option<Type>,
    },
    ListLength {
        value: Box<TypedExpr>,
        actor_arguments: Option<Type>,
    },
    TupleSize {
        value: Box<TypedExpr>,
        actor_arguments: Option<Type>,
    },
    Tuple(Vec<TypedExpr>),
    List {
        items: Vec<TypedExpr>,
        tail: Option<Box<TypedExpr>>,
    },
    Struct(Vec<(usize, TypedExpr)>),
    Project {
        value: Box<TypedExpr>,
        projection: Projection,
    },
    /// A copy of a tuple with one field replaced, as erlang:setelement/3
    /// returns; `index` counts from zero.
    TupleSet {
        tuple: Box<TypedExpr>,
        index: usize,
        value: Box<TypedExpr>,
    },
    DynamicTupleSet(tuple_set::DynamicTupleSet),
    DynamicTupleElement {
        tuple: Box<TypedExpr>,
        index: Box<TypedExpr>,
        actor_arguments: Option<Type>,
    },
    ListEndpoint {
        end: ListEnd,
        empty: ListFallback,
        list: Box<TypedExpr>,
        default: Option<Box<TypedExpr>>,
    },
    ListAppend(Box<TypedExpr>, Box<TypedExpr>),
    /// maps:to_list/1, keys/1, values/1, remove/2, take/2, merge/2 and
    /// from_keys/2 (analysis/maps.rs), with the built-in function's
    /// arguments in order. `tuples` holds each map layout's entry tuple for
    /// maps:to_list/1, and `domain` the key list's domain for from_keys/2.
    Maps {
        operation: MapsOperation,
        operands: Vec<TypedExpr>,
        tuples: Vec<Option<Type>>,
        domain: Option<ListDomain>,
    },
    /// `left -- right`: each element of `right` removes the first exactly
    /// equal element of `left`, as erlang:'--'/2 does.
    ListSubtract {
        left: Box<TypedExpr>,
        right: Box<TypedExpr>,
        left_domain: ListDomain,
        left_element: Option<Type>,
        right_domain: ListDomain,
        right_element: Option<Type>,
    },
    ListMyers {
        left: Box<TypedExpr>,
        right: Box<TypedExpr>,
        domains: [(ListDomain, Option<Type>); 2],
        element: Option<Type>,
        pair: Option<Type>,
        nested: Option<Box<list_myers::NestedDiff>>,
    },
    ListMyersInput(list_myers::Input),
    ListAppendTail {
        left: Box<TypedExpr>,
        right: Box<TypedExpr>,
        element: Type,
        layouts: Vec<Type>,
    },
    ListFlatten {
        list: Box<TypedExpr>,
        tail: Option<Box<TypedExpr>>,
    },
    ListDuplicate(Box<TypedExpr>, Box<TypedExpr>),
    ListSequence {
        operation: ListOperation,
        list: Box<TypedExpr>,
        index: Option<Box<TypedExpr>>,
        element: Option<Type>,
        hit: Option<Type>,
        origin: Option<FunctionId>,
    },
    BinaryCopy(Box<TypedExpr>, Option<Box<TypedExpr>>),
    Variable(u32),
    CaseValue {
        subject: usize,
        steps: Vec<MatchStep>,
    },
    BitLengthCheck {
        value: Box<TypedExpr>,
        width: BitPosition,
    },
    BitLiteralCheck {
        value: Box<TypedExpr>,
        offset: BitPosition,
        bytes: Vec<u8>,
    },
    BitSize {
        value: Box<TypedExpr>,
        in_bytes: bool,
        actor_arguments: Option<Type>,
    },
    BitPopulation(Box<TypedExpr>),
    BinaryPart {
        args: Vec<TypedExpr>,
        actor_arguments: Option<Type>,
    },
    BitOffset(BitPosition),
    Case {
        /// The operand used as a module in a lowered runtime dispatch.
        module_subject: Option<usize>,
        subjects: Vec<TypedExpr>,
        clauses: Vec<CaseClause>,
        exhaustive: bool,
        failure: MatchFailure,
    },
    Block(Vec<TypedExpr>),
    Call(FunctionId, Vec<TypedExpr>),
    Puts(Box<TypedExpr>, OutputChannel, bool),
    ConsVariants {
        items: Vec<TypedExpr>,
        tail: Box<TypedExpr>,
        layouts: Vec<Type>,
    },
    InspectScalar(Box<TypedExpr>),
    FlattenInspectionDocument {
        value: Box<TypedExpr>,
        layout: InspectionDocumentLayout,
        width: Option<usize>,
    },
    CustomInspectInput,
    CustomInspectLimit,
    InspectValue {
        value: Box<TypedExpr>,
        sorted_maps: bool,
        limit: usize,
        printable_limit: usize,
        width: Option<usize>,
        modes: InspectModes,
        colors: BTreeMap<InspectColor, String>,
        reset_color: String,
        custom: Option<InspectionDispatch>,
    },
    RecursiveList(Box<TypedExpr>),
    WidenImproperList(Box<TypedExpr>),
    RecursiveMapReturn {
        value: Box<TypedExpr>,
        field: usize,
    },
    BuiltinExceptionMessage(BuiltinMessage, Box<TypedExpr>),
    FunctionClauseMessage {
        exception: Box<TypedExpr>,
        fields: [usize; 4],
    },
    Argv,
    /// Reads an application environment cell. `present` sees the stored
    /// value as `EnvValue`; `absent` runs when nothing is stored.
    EnvRead {
        cell: usize,
        present: Box<TypedExpr>,
        absent: Option<Box<TypedExpr>>,
    },
    PersistentTermErase(usize),
    PersistentTermSnapshot(Box<TypedExpr>),
    LoggerPrimaryTransaction(Box<TypedExpr>),
    EnvValue,
    EnvWrite {
        cell: usize,
        layout: Type,
        value: Option<Box<TypedExpr>>,
        persistent: EnvironmentPersistence,
    },
    /// Evaluate every value before taking the application environment writer lock.
    EnvBatchWrite {
        cells: Vec<(usize, Type)>,
        values: Vec<TypedExpr>,
        persistent: EnvironmentPersistence,
    },
    EnvironmentCall(Box<app_env::EnvironmentCall>),
    EnvironmentArgument {
        index: usize,
        shared: bool,
    },
    EnvironmentSuspend(bool),
    EnvTransition {
        app: String,
        index: usize,
        load: bool,
        failure: Type,
    },
    EnvIfLoaded {
        index: usize,
        loaded: Box<TypedExpr>,
        unloaded: Box<TypedExpr>,
    },
    /// A process dictionary read, put, or erase. The current or previous
    /// value is `EnvValue` in `present`; `absent`, evaluated first like any
    /// argument, is the result when the key had none.
    Dictionary {
        cell: usize,
        layout: Type,
        action: DictAction,
        present: Box<TypedExpr>,
        absent: Box<TypedExpr>,
        undefined_is_absent: bool,
    },
    LegacyRandomSeed(Box<TypedExpr>, Type),
    LegacyRandomUniform(Box<TypedExpr>),
    BoundedRandom(Box<TypedExpr>),
    RandomUniform,
    SeedRandom(RandomAlgorithm, Box<TypedExpr>),
    Shuffle(Box<TypedExpr>),
    Join {
        items: Box<TypedExpr>,
        separator: Box<TypedExpr>,
        conversion: Option<(ListDomain, Box<TypedExpr>)>,
    },
    RangeNew {
        first: Box<TypedExpr>,
        last: Box<TypedExpr>,
        step: Option<Box<TypedExpr>>,
    },
}

pub enum BifArgumentDetails {
    Literal(String),
    Computed(Box<TypedExpr>),
    InvalidModule(Box<TypedExpr>, String, usize),
}

#[derive(Clone)]
pub enum TailMechanism {
    Loop(Vec<u32>),
    Become,
    Dispatch(usize),
}

#[derive(Clone, Copy)]
pub enum FunctionTail {
    Ordinary,
    Loop,
    Dispatch(usize),
}

pub struct Dispatcher {
    pub members: Vec<FunctionId>,
    pub result: Type,
}

pub enum ListDomain {
    Direct,
    Union(Type),
}

pub enum CollectionArm {
    List(Type),
    Range([usize; 3]),
}

pub enum ForDomain {
    List(ListDomain),
    ListOrRange {
        members: Vec<(usize, CollectionArm)>,
        element: Type,
    },
    Map,
    Range {
        first: usize,
        last: usize,
        step: usize,
    },
    Bits {
        width: usize,
    },
    VariableBits {
        measure: Box<TypedExpr>,
    },
}

pub struct CustomCollector {
    pub into: Box<TypedExpr>,
    pub initial: Type,
    pub callback: Type,
    pub accumulator: Type,
    pub append: Option<(Type, Box<TypedExpr>)>,
    pub done: Box<TypedExpr>,
    pub halt: Box<TypedExpr>,
}

pub enum CollectorValue {
    Callback,
    Initial,
    Item,
}

pub enum ForCollection {
    List,
    Binary,
    Bits,
    Map {
        key: Type,
        value: Type,
        seed_entries: Vec<Option<(Type, Type)>>,
        items: Vec<(Type, Type)>,
    },
    Seed,
}

pub fn analyze(
    definitions: &[Function],
    project: &Project,
    entry: FunctionId,
    target: Target,
) -> Result<Program, Diagnostic> {
    let mut functions = BTreeMap::new();
    for function in definitions {
        let id = FunctionId::new(&function.module, &function.name, function.arity);
        if functions.insert(id.clone(), function).is_some() {
            return Err(Diagnostic::error(
                "EXN-INTERNAL",
                format!("duplicate definition {id}"),
            ));
        }
    }

    let function = functions
        .get(&entry)
        .filter(|function| function.public)
        .ok_or_else(|| {
            Diagnostic::error("EXN-ENTRY", format!("public entry {entry} is missing"))
        })?;
    let mut analyzer = lower_functions(&functions, project, &entry, &function.span, target)?;
    analyzer.validate_recursive_maps()?;
    for module in functions.keys().filter_map(inspection::own_inspection) {
        analyzer
            .shapes
            .register_own_inspection(format!("Elixir.{module}"));
    }
    let (message_inspections, message_functions) = analyzer.message_inspections(&function.span);
    if analyzer.reachability.adapters.contains_key("rand.seed/2") {
        for function in analyzer.lowered.values() {
            let mut discarded = BTreeSet::new();
            function.body.walk(&mut |expr| {
                if let ExprKind::Block(items) = &expr.kind
                    && let Some((_, earlier)) = items.split_last()
                {
                    discarded.extend(earlier.iter().map(|item| &item.id));
                }
            });
            let mut used = None;
            function.body.walk(&mut |expr| {
                if matches!(expr.kind, ExprKind::SeedRandom(..)) && !discarded.contains(&expr.id) {
                    used.get_or_insert(&expr.span);
                }
            });
            if let Some(span) = used {
                return Err(Diagnostic::error(
                    "EXN-UNSUPPORTED",
                    "the native rand.seed/2 adapter requires discarding its returned generator state",
                ).at(span));
            }
        }
    }
    analyzer.reachability.excluded_functions = functions
        .iter()
        .filter(|(id, function)| {
            !function.lifted
                && !function.native_helper
                && !analyzer.instances.get(*id).is_some_and(|layouts| {
                    layouts
                        .values()
                        .any(|instance| analyzer.lowered.contains_key(instance))
                })
        })
        .map(|(id, _)| id.to_string())
        .collect();
    let mut reasons = CanonicalTypes::default();
    for function in analyzer.lowered.values() {
        function.body.walk(&mut |expr| {
            if let ExprKind::Transfer(_, reason, _) = &expr.kind {
                reasons.insert(reason.ty);
            }
        });
    }
    let transfer_type = if reasons.is_empty() {
        Type::ATOM
    } else {
        analyzer.shapes.union(reasons)
    };
    let mut suspending = BTreeSet::new();
    if target == Target::Actor {
        loop {
            let count = suspending.len();
            for (id, function) in &analyzer.lowered {
                if !suspending.contains(id) && function.body.suspends(&suspending) {
                    suspending.insert(id.clone());
                }
            }
            if suspending.len() == count {
                break;
            }
        }
    }
    let mut atom_inspections = BTreeMap::new();
    if analyzer
        .reachability
        .capabilities
        .contains_key(&Capability::SCALAR_INSPECTION)
    {
        for function in analyzer.lowered.values() {
            function.body.walk(&mut |expr| {
                if let ExprKind::Atom(name) = &expr.kind
                    && let Some(printed) = analyzer.atom_inspections.get(name)
                {
                    atom_inspections.insert(name.clone(), printed.clone());
                }
            });
        }
    }
    let prelude = project
        .runtime_loader
        .as_ref()
        .map(|loader| FunctionId::new(loader, "load", 0));
    let application_lifecycle = analyzer.application_lifecycle_specs();
    let undefined_exports = undefined::exports(&analyzer);
    if undefined_exports.is_some() {
        analyzer
            .release_modules
            .get_or_init(|| runtime_code::release_modules(project));
    }
    let mut program = Program {
        static_atoms: project.static_atoms.clone(),
        available_modules: analyzer
            .release_modules
            .take()
            .unwrap_or_else(|| project.available_modules.clone()),
        frame_applications: source_stack::frame_applications(project, &analyzer),
        undefined_exports,
        frontend_directory: project.frontend_directory.clone(),
        target,
        entry,
        prelude,
        on_load: project
            .on_load
            .iter()
            .map(|module| FunctionId::new(module, crate::wire::LOAD_CHECK, 0))
            .collect(),
        functions: analyzer.lowered,
        message_inspections,
        message_functions,
        reachability: analyzer.reachability,
        actor_message: analyzer.actor_message,
        ets_row: analyzer.ets_row,
        actor_exit: analyzer.actor_exit,
        actor_failures: analyzer.actor_failures,
        foreign: BTreeMap::new(),
        shared_foreign: Vec::new(),
        shapes: analyzer.shapes,
        dispatchers: Vec::new(),
        suspending,
        boxed_futures: BTreeSet::new(),
        transfer_type,
        atom_words: BTreeMap::new(),
        atom_inspections,
        #[cfg(feature = "independent")]
        local_dispatch: analyzer.env.local_dispatch,
        application_env: analyzer.env.cells,
        application_lifecycle,
    };
    watched_reasons::check(&program)?;
    if program
        .reachability
        .capabilities
        .contains_key(&Capability::ETF_WORKER)
    {
        for function in program.functions.values() {
            let mut invalid = None;
            function.body.walk(&mut |expr| {
                let error = match &expr.kind {
                    ExprKind::Puts(_, OutputChannel::Stdout, _) => {
                        Some("the ETF worker reserves stdout for framed replies")
                    }
                    ExprKind::EtfServe { body, .. } if body.suspends(&program.suspending) => {
                        Some("the ETF worker handler must complete synchronously")
                    }
                    _ => None,
                };
                if let Some(message) = error {
                    invalid.get_or_insert_with(|| {
                        Diagnostic::error("EXN-ETF", message).at(&expr.span)
                    });
                }
            });
            if let Some(error) = invalid {
                return Err(error);
            }
        }
    }
    if program
        .reachability
        .capabilities
        .contains_key(&Capability::REGEX_REPLACE_CALLBACK)
    {
        for function in program.functions.values() {
            let mut invalid = None;
            function.body.walk(&mut |expr| {
                if let ExprKind::RegexReplace {
                    callback: Some((_, body)),
                    ..
                } = &expr.kind
                    && body.suspends(&program.suspending)
                {
                    invalid.get_or_insert_with(|| {
                        Diagnostic::error(
                            "EXN-ACTOR-UNSUPPORTED",
                            "regex replacement callbacks must complete synchronously",
                        )
                        .at(&expr.span)
                    });
                }
            });
            if let Some(error) = invalid {
                return Err(error);
            }
        }
    }
    if program
        .reachability
        .capabilities
        .contains_key(&Capability::C_FFI)
    {
        let mut release_symbols = BTreeSet::new();
        for function in program.functions.values() {
            function.body.walk(&mut |expr| {
                if let ExprKind::ForeignScope { release, .. } = &expr.kind {
                    release_symbols.insert(release.symbol.as_str());
                }
            });
        }
        let mut records = BTreeMap::new();
        for function in program.functions.values() {
            let mut conflict = None;
            function.body.walk(&mut |expr| {
                let prototypes = match &expr.kind {
                    ExprKind::ForeignCall { prototype, library, .. } => {
                        let shared = library.is_some();
                        if !shared && release_symbols.contains(prototype.symbol.as_str()) {
                            conflict.get_or_insert_with(|| Diagnostic::error(
                                "EXN-FFI",
                                "a scoped C release function can only be invoked by ExNative.FFI.with_handle/4",
                            ).at(&expr.span));
                        }
                        [Some((prototype, shared)), None]
                    }
                    ExprKind::ForeignScope { acquire, release, .. } => [
                        Some((acquire, false)), Some((release, false))
                    ],
                    _ => [None, None],
                };
                for (prototype, shared) in prototypes.into_iter().flatten() {
                    if shared {
                        if !program.shared_foreign.contains(prototype) {
                            program.shared_foreign.push(prototype.clone());
                        }
                    } else {
                        let previous = program
                            .foreign
                            .entry(prototype.symbol.clone())
                            .or_insert_with(|| prototype.clone());
                        if previous != prototype {
                            conflict.get_or_insert_with(|| {
                                Diagnostic::error(
                                    "EXN-FFI",
                                    format!("conflicting C declarations for {}", prototype.symbol),
                                )
                                .at(&expr.span)
                            });
                        }
                    }
                    for record in prototype.records() {
                        let previous = records.entry(&record.tag).or_insert(record);
                        if *previous != record {
                            conflict.get_or_insert_with(|| {
                                Diagnostic::error(
                                    "EXN-FFI",
                                    format!("conflicting C definitions for {}", record.name()),
                                )
                                .at(&expr.span)
                            });
                        }
                    }
                }
            });
            if let Some(error) = conflict {
                return Err(error);
            }
        }
    }
    if program
        .reachability
        .capabilities
        .contains_key(&Capability::FINITE_ATOM_WORDS)
    {
        program.atom_words = atom_words::resolve(&program)?;
    }
    tail::lower(&mut program, &analyzer.recursive)?;
    if let Some(path) = numeric::bigint_reason(&program) {
        program
            .reachability
            .capabilities
            .insert(Capability::BIGINT, path);
        program.reachability.dependencies.push("ibig".to_owned());
    }
    if program.uses_graphemes() {
        program
            .reachability
            .dependencies
            .push("unicode-segmentation".to_owned());
    }
    if program.uses_regex() {
        program.reachability.dependencies.push("pcre2".to_owned());
    }
    if program.uses_float_text() {
        program.reachability.dependencies.push("otp-ryu".to_owned());
    }
    for library in MathLibrary::ALL {
        if program.uses_math_library(library) {
            for name in library.linked_crates() {
                if !program
                    .reachability
                    .dependencies
                    .iter()
                    .any(|known| known == name)
                {
                    program.reachability.dependencies.push((*name).to_owned());
                }
            }
        }
    }
    if target == Target::Actor {
        program.reachability.capabilities.insert(
            Capability::ACTORS,
            vec![program.entry.to_string(), "actors".to_owned()],
        );
        program.reachability.dependencies.push("tokio".to_owned());
    }
    if program.uses_network() {
        program.reachability.dependencies.push("socket2".to_owned());
    }
    if program.uses_tls() {
        program
            .reachability
            .dependencies
            .push("exnative-tls".to_owned());
    }
    if program.uses_udp() || program.uses_local_calendar() {
        program.reachability.dependencies.push("libc".to_owned());
    }
    Ok(program)
}

fn lower_functions<'a>(
    definitions: &'a BTreeMap<FunctionId, &'a Function>,
    project: &'a Project,
    entry: &FunctionId,
    span: &Span,
    target: Target,
) -> Result<Analyzer<'a>, Diagnostic> {
    let mut shapes = Shapes::with_modules(
        definitions
            .values()
            .filter_map(|f| f.module_atom.as_deref()),
    );
    let mut env_layouts = BTreeMap::new();
    let mut env_deletions = BTreeSet::new();
    let mut env_lifecycle = BTreeSet::new();
    let mut env_controller = false;
    let mut return_layouts = ReturnLayouts::new();
    let mut catches = catch::Recursion::default();
    let mut actor_message = None;
    let mut caught_stack_layout = None;
    let mut mailbox_exit = None;
    let mut ets_row = None;
    let mut actor_exit = Type::ATOM;
    let mut actor_exit_additions = CanonicalTypes::default();
    let mut server_requests = BTreeSet::<gen_server::Request>::new();
    let mut server_states = BTreeMap::new();
    let mut server_replies = CanonicalTypes::default();
    let mut callback_replies = BTreeMap::new();
    let mut server_failures = CanonicalTypes::default();
    let mut startup_failures = BTreeMap::new();
    let mut recursive_calls = BTreeSet::new();
    let mut server_continuations = BTreeMap::new();
    // Some functions grow a fresh structural layout on every recursive call.
    // Bound refinement before those layouts reach native code generation.
    let mut remaining = 16;
    let actor_tuple_tags = io_scan::actor_tuple_tags(target, definitions);
    // A keyword list first created in runtime.exs has no build-time
    // element layout. Type the actual loader once before attempting
    // projections in the entry. Later passes still join all app writes.
    #[cfg(feature = "independent")]
    let mut seed_keywords = project.runtime_loader.as_ref().filter(|_| {
        project.runtime_writes.iter().any(|write| {
            matches!(write.path.as_slice(), [app, key]
                if matches!(write.value, crate::direct::BootValue::Keyword)
                    && !project.application_env.iter().any(|env| &env.app == app && &env.key == key))
        })
    });
    let mut analyzer = loop {
        shapes.clear_recursive_maps();
        let mut analyzer = Analyzer {
            target,
            startup_child: false,
            release_modules: std::cell::OnceCell::new(),
            definitions,
            actor_tuple_tags: Rc::clone(&actor_tuple_tags),
            project,
            env: app_env::EnvState::default(),
            env_layouts: env_layouts.clone(),
            env_deletions: env_deletions.clone(),
            env_lifecycle: env_lifecycle.clone(),
            env_controller,
            lowered: BTreeMap::new(),
            instances: BTreeMap::new(),
            next_instance: 0,
            next_inspection_site: 0,
            active: BTreeMap::new(),
            pending_recursive_maps: BTreeMap::new(),
            recursive: BTreeSet::new(),
            stack: Vec::new(),
            hint_base: 0,
            hint_cycle: None,
            shapes,
            return_layouts,
            catches,
            actor_message,
            caught_stack_layout,
            caught_stack_depth: None,
            caught_bindings: reraise::CaughtBindings::default(),
            stacktrace_requested: false,
            argument_lists: BTreeMap::new(),
            ets_row,
            actor_exit,
            actor_failures: None,
            servers: gen_server::ServerAnalysis {
                previous: server_requests.clone(),
                previous_states: server_states.clone(),
                prior_replies: server_replies.clone(),
                prior_callback_replies: callback_replies.clone(),
                prior_failures: server_failures.clone(),
                prior_startup_failures: startup_failures.clone(),
                recursive_calls: recursive_calls.clone(),
                prior_continuations: server_continuations.clone(),
                ..Default::default()
            },
            observed_messages: Messages::default(),
            observed_exits: CanonicalTypes::default(),
            atom_inspections: BTreeMap::new(),
            ansi_inspections: BTreeMap::new(),
            reachability: Reachability {
                adapter_registry: 1,
                entry: entry.to_string(),
                functions: BTreeMap::new(),
                excluded_functions: Vec::new(),
                adapters: BTreeMap::new(),
                capabilities: BTreeMap::new(),
                dependencies: Vec::new(),
                original: BTreeMap::new(),
                original_macro_expansions: BTreeMap::new(),
                unmeasured_macro_functions: BTreeSet::new(),
            },
        };
        #[cfg(feature = "independent")]
        if let Some(loader) = seed_keywords.take() {
            analyzer.visit(&FunctionId::new(loader, "load", 0), &[], span)?;
            env_layouts = analyzer.refined_environment();
            shapes = analyzer.shapes;
            return_layouts = ReturnLayouts::new();
            catches = catch::Recursion::default();
            continue;
        }
        // Reserve the entry's normal instance before a callback can
        // specialize it for startup. Analyze callbacks first so clients
        // see the initial states of servers started during module load,
        // including on the first pass through a typed expression.
        if !project.on_load.is_empty() {
            analyzer.instance_id(
                entry,
                &(
                    vec![],
                    vec![],
                    Default::default(),
                    Default::default(),
                    project.startup_phase(entry),
                ),
            );
        }
        let mut roots = vec![entry.clone()];
        for module in &project.on_load {
            let hook = FunctionId::new(module, crate::wire::LOAD_CHECK, 0);
            analyzer.visit(&hook, &[], span)?;
            roots.push(hook);
        }
        analyzer.visit(entry, &[], span)?;
        // config/runtime.exs runs before the entry. Its assignments are
        // combined with application writes during environment refinement.
        if let Some(loader) = &project.runtime_loader {
            let loader = FunctionId::new(loader, "load", 0);
            analyzer.visit(&loader, &[], span)?;
            roots.push(loader);
        }
        let catch_changed = analyzer.refine_catches()?;
        let provisional = std::mem::take(&mut analyzer.catches.provisional);
        catches = std::mem::take(&mut analyzer.catches);
        analyzer.retain_reached_functions(&roots);
        analyzer.reconcile_server_addresses();
        // All observations come from the same lowered program. Advance the
        // approximations together before rebuilding their consumers.
        let mut unstable = None;
        let mut retain_return_hints = false;
        if analyzer.shapes.finish_message_fields() {
            unstable = Some("recursive mailbox fields did not stabilize");
        }
        let state_changed = analyzer
            .shapes
            .finish_server_states(&server_states, &mut analyzer.servers.observed_states);
        let server_changed = state_changed
            || analyzer.servers.observed != server_requests
            || !canonical::stable(&server_states, &analyzer.servers.observed_states)
            || analyzer.servers.observed_replies != server_replies
            || analyzer.servers.callback_replies != callback_replies
            || !canonical::stable(
                &server_continuations,
                &analyzer.servers.observed_continuations,
            );
        if server_changed {
            unstable = Some("GenServer request layouts did not stabilize");
        }
        // Refine the layouts and possible absence of mutated environment cells.
        let refined_env = analyzer.refined_environment();
        if !canonical::stable(&analyzer.env_layouts, &refined_env)
            || analyzer.env.deletions != env_deletions
            || analyzer.env.lifecycle != env_lifecycle
            || analyzer.env.controller != env_controller
        {
            unstable.get_or_insert("application environment layouts did not stabilize");
            env_layouts = refined_env;
            env_deletions.clone_from(&analyzer.env.deletions);
            env_lifecycle.clone_from(&analyzer.env.lifecycle);
            env_controller = analyzer.env.controller;
        }
        if analyzer
            .reachability
            .capabilities
            .contains_key(&Capability::ETS)
        {
            let mut rows = CanonicalTypes::default();
            for function in analyzer.lowered.values() {
                function.body.walk(&mut |expr| {
                    if let ExprKind::Ets(call) = &expr.kind {
                        rows.extend(call.rows.iter().copied());
                    }
                });
            }
            let refined = (!rows.is_empty()).then(|| analyzer.shapes.union(rows));
            if refined.map(Type::canonical_key) != ets_row.map(Type::canonical_key) {
                unstable.get_or_insert("ETS object layout did not stabilize");
                ets_row = refined;
            }
        }
        if target == Target::Actor || analyzer.stacktrace_requested {
            let mut messages = Messages::default();
            let mut packet_replies = Vec::new();
            let mut reasons = CanonicalTypes::from_iter([Type::ATOM]);
            let mut exit_transfers = CanonicalTypes::default();
            reasons.extend(analyzer.servers.recursive_reasons.iter());
            for function in analyzer.lowered.values() {
                function.body.walk(&mut |expr| match &expr.kind {
                    ExprKind::ActorSend { value, .. } => {
                        messages.insert((value.ty, value.first_tuple_atom().map(str::to_owned)));
                    }
                    ExprKind::ActorTimer(TimerCall {
                        message: Some(message),
                        ..
                    }) => {
                        messages.insert((*message, None));
                    }
                    ExprKind::ActorSpawn {
                        settings: Some(settings),
                        ..
                    } => {
                        messages.extend([(settings.down, None), (settings.exit, None)]);
                    }
                    ExprKind::ActorMonitor {
                        message,
                        options: None,
                        ..
                    }
                    | ExprKind::ActorSpawn {
                        signal: Some(SpawnSignal::Down(message)),
                        ..
                    } => messages.insert_down(*message),
                    ExprKind::ActorMonitor { message, .. }
                    | ExprKind::ActorLink {
                        message: Some(message),
                        ..
                    }
                    | ExprKind::ActorSpawn {
                        signal: Some(SpawnSignal::Exit(message)),
                        ..
                    } => {
                        messages.insert((*message, None));
                    }
                    ExprKind::ActorExitSignal {
                        reason, message, ..
                    } => {
                        reasons.insert(reason.ty);
                        exit_transfers.insert(reason.ty);
                        messages.insert((*message, None));
                    }
                    ExprKind::SupervisorStart(plan) => {
                        messages.insert((plan.exit_message, None));
                        messages.insert_down(plan.down_message);
                        reasons.extend(plan.start_errors.iter());
                    }
                    ExprKind::ApplicationStart(plan) => {
                        messages.insert((plan.exit_message, None));
                        messages.insert_down(plan.down_message);
                        reasons.extend(plan.start_errors.iter());
                    }
                    ExprKind::GenServerReply(reply) => {
                        messages.extend(reply.routes.iter().map(|route| (route.message, None)));
                    }
                    ExprKind::EnvironmentCall(call) => {
                        let reply = call.failures.as_ref().and_then(|plan| plan.late_reply);
                        messages.extend(reply.map(|message| (message, None)));
                    }
                    ExprKind::GenServerRequest(request) => {
                        messages.insert((request.message, Some(request.kind.tag().into())));
                        if let Some(call) = &request.call {
                            messages.insert_down(call.down);
                            messages.extend(call.replies.iter().map(|&reply| (reply, None)));
                        }
                    }
                    ExprKind::GenServerStart(plan) => {
                        analyzer.packet_replies(plan, &mut packet_replies);
                        messages.extend(plan.exit_message.map(|message| (message, None)));
                        reasons.extend(plan.exits.iter());
                    }
                    ExprKind::Transfer(TransferKind::Exit, reason, _) => {
                        reasons.insert(reason.ty);
                        exit_transfers.insert(reason.ty);
                    }
                    kind => {
                        let sent = socket_active::sent_by(kind).iter();
                        messages.extend(sent.flat_map(|messages| messages.tagged()));
                    }
                });
            }
            for (kind, reply) in packet_replies {
                let reference = analyzer.server_reply_tag(kind);
                messages.insert((analyzer.shapes.tuple(vec![reference, reply]), None));
            }
            let mut refined_stack = None;
            let mut exceptions = CanonicalTypes::default();
            if let Some(failures) = analyzer.actor_failures() {
                if analyzer.stacktrace_requested {
                    refined_stack = Some(failures.stack_body);
                }
                exceptions.extend(
                    failures
                        .raised
                        .values()
                        .chain(failures.library.values())
                        .chain(failures.thrown.values())
                        .chain(failures.erlang.values())
                        .chain(failures.exceptions.values())
                        .chain(failures.matched.values().map(|(_, layout)| layout))
                        .chain(failures.bad_boolean.values().map(|(_, layout)| layout))
                        .map(|layout| layout.reason),
                );
                if let Some(arithmetic) = &failures.arithmetic {
                    exceptions.insert(arithmetic.reason);
                }
                exceptions.extend(failures.raised_arithmetic);
                exceptions.extend(failures.cond_clause);
                exceptions.extend(failures.timeout_value);
                exceptions.extend(failures.badarg);
                exceptions.extend(failures.erlang_atom);
                if let Some(layout) = &failures.function_clause {
                    exceptions.insert(layout.reason);
                }
                analyzer.actor_failures = Some(failures);
            }
            analyzer.termination_exits(&mut exceptions);
            reasons.extend(exceptions.iter());
            if analyzer.servers.startup_failures != startup_failures {
                startup_failures = analyzer.servers.startup_failures.clone();
                unstable = Some("GenServer initializer exception layouts did not stabilize");
            }
            // A synchronous call observes the same terminal event as a
            // monitor. Refine the exception layouts independently of the
            // complete exit union, which can already contain a layout
            // for an unrelated explicit exit with the same shape.
            if !analyzer.servers.observed.is_empty() {
                if analyzer
                    .shapes
                    .recursive_actor_exit_body(actor_exit)
                    .is_some()
                {
                    analyzer
                        .servers
                        .find_call_cycles(&mut analyzer.shapes, &exceptions);
                }
                if exceptions != server_failures
                    || analyzer.servers.recursive_calls != recursive_calls
                {
                    recursive_calls = analyzer.servers.recursive_calls.clone();
                    server_failures = exceptions;
                    unstable = Some("GenServer exception layouts did not stabilize");
                }
            }
            let refined =
                (!messages.is_empty()).then(|| analyzer.shapes.union_with_tags(messages.tagged()));
            // A receive can see messages from any sender, including senders
            // discovered on a later pass. Preserve tuple dispatch tags while
            // widening atom values as at other shared call boundaries.
            let refined = refined.map(|ty| analyzer.shapes.parameter(ty));
            let bound_exit = analyzer.shapes.recursive_actor_exit_body(actor_exit);
            if bound_exit.is_some() {
                reasons.remove(actor_exit);
            }
            let refined_exit = analyzer.shapes.union(reasons);
            // Exit signals cross a shared actor boundary. The receiving
            // function may already have widened the previous exit through
            // a parameter. Use the same approximation here so a recursively
            // wrapped exit can recover its nominal layout.
            let refined_exit = analyzer.shapes.parameter(refined_exit);
            let previous_exit = bound_exit.unwrap_or(actor_exit);
            // Clearing the mailbox approximation can hide worker exits for one pass.
            // Keep the recursive union available to consumers until those exits return.
            let refined_exit = match bound_exit {
                Some(body) if refined_exit.is_atom() => body,
                _ => refined_exit,
            };
            // A union inside an exit payload can flatten the entire previous
            // exit layout into its members. Carry the other members in the
            // recursive layout so the next join can keep its recursive name.
            let mut joined = CanonicalTypes::default();
            if refined_exit.canonical_key() != previous_exit.canonical_key() {
                for earlier in std::iter::once(previous_exit).chain(mailbox_exit) {
                    joined.extend(
                        analyzer
                            .shapes
                            .wrapped_union_additions(refined_exit, earlier),
                    );
                }
            }
            let joins_exit_cycle = !joined.is_empty();
            actor_exit_additions.extend(joined);
            // A top-level exit transfer can join a recursive exit slot with an
            // extra reason. Once that reason enters the recursive body, the
            // join collapses back to the slot and `reasons.remove(actor_exit)`
            // would drop it, oscillating on every pass. Carry the extra
            // members forward in `actor_exit_additions`.
            if let Some(body) = bound_exit {
                for transfer in exit_transfers {
                    if transfer.canonical_key() != actor_exit.canonical_key() {
                        let widened = analyzer.shapes.parameter(transfer);
                        actor_exit_additions
                            .extend(analyzer.shapes.union_superset_additions(widened, body));
                    }
                }
            }
            // Receives read the prior mailbox, whose exit layout can lag the
            // current approximation by one pass.
            let introduces_exit_cycle = bound_exit.is_none()
                && refined_exit.canonical_key() != actor_exit.canonical_key()
                && (joins_exit_cycle
                    || std::iter::once(actor_exit)
                        .chain(mailbox_exit)
                        .any(|layout| {
                            !layout.is_atom()
                                && layout.canonical_key() != refined_exit.canonical_key()
                                && analyzer.shapes.layout_contains(refined_exit, layout)
                        }));
            let refined_exit = if actor_exit_additions.is_empty() {
                refined_exit
            } else {
                analyzer
                    .shapes
                    .union(std::iter::once(refined_exit).chain(actor_exit_additions.iter()))
            };
            let bound_stack = caught_stack_layout
                .and_then(|slot| analyzer.shapes.recursive_source_stack_body(slot));
            let previous_message =
                actor_message.map(|ty| analyzer.shapes.mailbox_body(ty).unwrap_or(ty));
            let messages_changed =
                refined.map(Type::canonical_key) != previous_message.map(Type::canonical_key);
            let exits_changed = refined_exit.canonical_key() != previous_exit.canonical_key();
            let stack_changed = refined_stack.map(Type::canonical_key)
                != bound_stack.or(caught_stack_layout).map(Type::canonical_key);
            if messages_changed || exits_changed || stack_changed {
                // A nominal stack keeps its identity across passes.
                // Dropping recursive return hints here can make a
                // formatter alternate between its base and complete results.
                // Recheck these hints against the next complete lowering.
                retain_return_hints =
                    bound_stack.is_some() && refined_stack.is_some() && !server_changed;
                // An argument in a frame can hold an earlier stack, for example
                // in the metadata of an event. It may have reached the call
                // through a parameter, which widens it like an exit.
                let recurs =
                    caught_stack_layout
                        .zip(refined_stack)
                        .is_some_and(|(previous, body)| {
                            let widened = analyzer.shapes.parameter(previous);
                            previous.canonical_key() != body.canonical_key()
                                && [previous, widened]
                                    .into_iter()
                                    .any(|layout| analyzer.shapes.layout_contains(body, layout))
                        });
                caught_stack_layout = match (caught_stack_layout, refined_stack) {
                    (Some(slot), Some(body)) if bound_stack.is_some() => {
                        analyzer.shapes.bind_recursive_source_stack(slot, body);
                        Some(slot)
                    }
                    (_, Some(body)) if recurs => {
                        Some(analyzer.shapes.reserve_recursive_source_stack(body))
                    }
                    (_, layout) => layout,
                };
                unstable.get_or_insert(if messages_changed {
                    "actor message layouts did not stabilize"
                } else if exits_changed {
                    "actor exit layouts did not stabilize"
                } else {
                    "caught stack layouts did not stabilize"
                });
                if introduces_exit_cycle {
                    actor_exit = analyzer.shapes.reserve_recursive_actor_exit(refined_exit);
                    actor_message = analyzer.shapes.refine_mailbox(None, None);
                    mailbox_exit = None;
                } else {
                    actor_message = analyzer.shapes.refine_mailbox(actor_message, refined);
                    mailbox_exit = actor_message.map(|_| actor_exit);
                    if bound_exit.is_some() {
                        analyzer
                            .shapes
                            .bind_recursive_actor_exit(actor_exit, refined_exit);
                    } else {
                        actor_exit = refined_exit;
                    }
                }
            }
        }
        if let Some(message) = unstable {
            remaining -= 1;
            if remaining == 0 {
                return Err(Diagnostic::error("EXN-TYPE-UNRESOLVED", message).at(span));
            }
            if !retain_return_hints || analyzer.recursive.is_empty() {
                if server_changed {
                    server_requests = analyzer.servers.observed;
                    server_states = analyzer.servers.observed_states;
                    server_replies = analyzer.servers.observed_replies;
                    callback_replies = analyzer.servers.callback_replies;
                    server_continuations = analyzer.servers.observed_continuations;
                }
                shapes = analyzer.shapes;
                return_layouts = ReturnLayouts::new();
                continue;
            }
            // Advance the recursive results in the same pass. The next
            // lowering validates the hints against each instance body.
        } else if catch_changed {
            remaining -= 1;
            if remaining == 0 {
                return Err(Diagnostic::error(
                    "EXN-TYPE-UNRESOLVED",
                    "recursive catch payloads did not stabilize",
                )
                .at(span));
            }
            // Refining a handler can add a success path. Preserve previous
            // return hints and validate them against the next complete pass.
            shapes = analyzer.shapes;
            return_layouts = analyzer.return_layouts;
            continue;
        }
        if analyzer.recursive.is_empty() {
            break analyzer;
        }

        // A recursive call can be analyzed using only its base clause. Rebuild
        // its consumers when a later clause changes the result representation.
        let mut mismatches = provisional;
        mismatches.retain(|id, _| analyzer.lowered.contains_key(id));
        for function in analyzer.lowered.values() {
            function.body.walk(&mut |expr| {
                if let ExprKind::Call(target, _) = &expr.kind
                    && expr.ty.canonical_key() != analyzer.lowered[target].body.ty.canonical_key()
                {
                    mismatches
                        .entry(target.clone())
                        .or_insert_with(|| expr.span.clone());
                }
            });
        }
        let Some((target, call)) = mismatches.first_key_value() else {
            if unstable.is_some() {
                shapes = analyzer.shapes;
                return_layouts = analyzer.return_layouts;
                continue;
            }
            break analyzer;
        };
        if unstable.is_none() {
            remaining -= 1;
        }
        if remaining == 0 {
            return Err(Diagnostic::error(
                "EXN-TYPE-UNRESOLVED",
                format!("recursive return layout of {target} did not stabilize"),
            )
            .at(call));
        }
        for (source, instances) in &analyzer.instances {
            for (args, instance) in instances {
                if mismatches.contains_key(instance) {
                    let body = &analyzer.lowered[instance].body;
                    let mut layout = body.ty;
                    if wraps_recursive_call(body, instance, false)
                        && analyzer.shapes.is_flattenable_list(layout)
                    {
                        let leaves = flattened_elements(&analyzer.shapes, layout);
                        if !leaves.is_empty()
                            && leaves.iter().all(|ty| ty.comparison_rank().is_some())
                        {
                            let leaf = analyzer.shapes.union(leaves);
                            layout = analyzer.shapes.recursive_list(leaf);
                        }
                    }
                    if extends_recursive_tail(body, instance) {
                        layout = widen_improper_return(&mut analyzer.shapes, layout);
                    }
                    if let Some(&prior) = analyzer
                        .return_layouts
                        .get(source)
                        .and_then(|table| table.get(args))
                        && let Some(candidate) = analyzer
                            .shapes
                            .recursive_tuple_candidate(prior, layout)
                            .or_else(|| analyzer.shapes.recursive_cons_candidate(prior, layout))
                    {
                        layout = candidate;
                    }
                    analyzer
                        .return_layouts
                        .entry(source.clone())
                        .or_default()
                        .insert(args.clone(), layout);
                }
            }
        }
        shapes = analyzer.shapes;
        return_layouts = analyzer.return_layouts;
    };
    analyzer.check_registry_projections()?;
    if let Some(diagnostic) = analyzer.env.unknown_application.take() {
        return Err(diagnostic);
    }
    Ok(analyzer)
}

struct RecursiveMapReturn {
    layout: Type,
    field: usize,
    variable: Type,
}

struct CallFrame {
    arguments: Vec<Type>,
    direct: bool,
    started_servers: BTreeSet<u32>,
    source: FunctionId,
    instance: FunctionId,
    /// The call that entered this function.
    entry: Span,
    inspection_options: BTreeMap<u32, inspection::InspectionOptions>,
    registry_specs: BTreeMap<u32, ets_projection::RegistrySpec>,
    /// Variables known to hold a literal module, so `variable.f(...)` calls
    /// resolve statically.
    receivers: BTreeMap<u32, String>,
    read_parameters: app_env::ReadParameters,
    exports: BTreeSet<(u32, String, usize)>,
    /// Clauses, by the body, and values of matches whose patterns cannot match
    /// for the types of this instance (never_returns/source.rs).
    impossible: BTreeSet<String>,
}

#[derive(Clone)]
struct Callable {
    target: FunctionId,
    layout: Type,
    remote: bool,
    captures: Vec<Type>,
    captures_after_arguments: bool,
    literal_captures: BTreeMap<usize, String>,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum StartupPhase {
    ModuleLoad,
    Configuration,
    Overlapping,
    Running,
}

/// Argument layouts, literal selectors, configuration reads, Registry result
/// types and which settings are visible at this point in startup.
/// A literal can specialize an instance without being a module receiver.
type InstanceKey = (
    Vec<TypeKey>,
    Vec<(usize, String)>,
    app_env::ReadParameters,
    BTreeMap<u32, Option<TypeKey>>,
    StartupPhase,
);

type ReturnLayouts = BTreeMap<FunctionId, BTreeMap<InstanceKey, Type>>;

impl crate::wire::Project {
    fn startup_phase(&self, root: &FunctionId) -> StartupPhase {
        if root.name == crate::wire::LOAD_CHECK && self.on_load.contains(&root.module) {
            StartupPhase::ModuleLoad
        } else if root.name == "load" && Some(&root.module) == self.runtime_loader.as_ref() {
            StartupPhase::Configuration
        } else {
            StartupPhase::Running
        }
    }

    #[cfg(feature = "independent")]
    fn startup_function(&self, root: &FunctionId) -> bool {
        self.startup_phase(root) != StartupPhase::Running
    }
}

struct Analyzer<'a> {
    target: Target,
    startup_child: bool,
    release_modules: std::cell::OnceCell<Vec<String>>,
    definitions: &'a BTreeMap<FunctionId, &'a Function>,
    actor_tuple_tags: Rc<BTreeMap<usize, BTreeSet<String>>>,
    project: &'a Project,
    env: app_env::EnvState,
    env_layouts: BTreeMap<app_env::EnvKey, Type>,
    env_deletions: BTreeSet<app_env::EnvKey>,
    env_lifecycle: BTreeSet<String>,
    env_controller: bool,
    lowered: BTreeMap<FunctionId, LoweredFunction>,
    instances: BTreeMap<FunctionId, BTreeMap<InstanceKey, FunctionId>>,
    next_instance: usize,
    next_inspection_site: usize,
    active: BTreeMap<FunctionId, Vec<Type>>,
    pending_recursive_maps: BTreeMap<FunctionId, RecursiveMapReturn>,
    recursive: BTreeSet<FunctionId>,
    stack: Vec<CallFrame>,
    /// First frame in the current chain of direct calls.
    hint_base: usize,
    hint_cycle: Option<usize>,
    reachability: Reachability,
    shapes: Shapes,
    return_layouts: ReturnLayouts,
    catches: catch::Recursion,
    actor_message: Option<Type>,
    caught_stack_layout: Option<Type>,
    caught_stack_depth: Option<usize>,
    caught_bindings: reraise::CaughtBindings,
    stacktrace_requested: bool,
    argument_lists: builtin_call::ArgumentLists,
    ets_row: Option<Type>,
    actor_exit: Type,
    actor_failures: Option<ActorFailures>,
    servers: gen_server::ServerAnalysis,
    observed_messages: Messages,
    observed_exits: CanonicalTypes,
    atom_inspections: BTreeMap<String, String>,
    ansi_inspections: BTreeMap<String, String>,
}

impl Analyzer<'_> {
    fn validate_recursive_maps(&self) -> Result<(), Diagnostic> {
        if !self.shapes.has_recursive_map_slots() {
            return Ok(());
        }
        let unresolved = |ty| self.shapes.reaches_unbound_recursive_map(ty);
        for function in self.lowered.values() {
            let mut span = function
                .params
                .iter()
                .any(|(_, ty)| unresolved(*ty))
                .then_some(&function.span);
            function.body.walk(&mut |expression| {
                if span.is_none() && unresolved(expression.ty) {
                    span = Some(&expression.span);
                }
            });
            if let Some(span) = span {
                return Err(Diagnostic::error(
                    "EXN-TYPE-UNRESOLVED",
                    "unresolved recursive map layout",
                )
                .at(span));
            }
        }
        Ok(())
    }

    fn retain_reached_functions(&mut self, roots: &[FunctionId]) {
        let mut reached = BTreeSet::new();
        let mut pending = roots.to_vec();
        while let Some(id) = pending.pop() {
            if !reached.insert(id.clone()) {
                continue;
            }
            self.lowered[&id].body.walk(&mut |expr| match &expr.kind {
                ExprKind::Call(target, _)
                | ExprKind::RaiseException {
                    message: RaisedMessage::Callback(target, _),
                    ..
                } => pending.push(target.clone()),
                _ => {}
            });
        }
        if reached.len() == self.lowered.len() {
            return;
        }
        self.lowered.retain(|id, _| reached.contains(id));
        self.recursive.retain(|id| reached.contains(id));
        let reached_names: BTreeSet<_> = reached.iter().map(ToString::to_string).collect();
        self.reachability
            .functions
            .retain(|name, _| reached_names.contains(name));
    }

    fn reported_function(&self, id: &FunctionId) -> FunctionId {
        let function = self.definitions[id];
        if let Some(origin) = &function.enumerable_origin {
            FunctionId::new(&id.module, origin, 3)
        } else if function.enumerable_source.is_some() {
            FunctionId::new(&id.module, "reduce", 3)
        } else {
            id.clone()
        }
    }

    fn path(&self, end: &str) -> Vec<String> {
        self.stack
            .iter()
            .map(|frame| self.reported_function(&frame.source).to_string())
            .chain([end.to_owned()])
            .collect()
    }

    fn reject(&self, code: &str, message: impl Into<String>, span: &Span) -> Diagnostic {
        self.with_path(Diagnostic::error(code, message).at(self.reported_span(span)))
    }

    // A failure inside captured standard library code is reported at the call
    // where the program entered that code, because the library source is not
    // part of the project. The path still names every function on the way.
    fn reported_span<'s>(&'s self, span: &'s Span) -> &'s Span {
        let library = |frame: &CallFrame| {
            self.definitions
                .get(&frame.source)
                .is_some_and(|definition| definition.adapter_fallback)
        };
        match self.stack.last() {
            Some(top) if library(top) => self
                .stack
                .iter()
                .find(|frame| library(frame))
                .map_or(span, |frame| &frame.entry),
            _ => span,
        }
    }

    fn with_path(&self, mut diagnostic: Diagnostic) -> Diagnostic {
        diagnostic.path = self
            .stack
            .iter()
            .map(|frame| self.reported_function(&frame.source).to_string())
            .collect();
        diagnostic
    }

    fn instance_id(&mut self, id: &FunctionId, key: &InstanceKey) -> FunctionId {
        if let Some(instance) = self.instances.get(id).and_then(|layouts| layouts.get(key)) {
            return instance.clone();
        }
        let instance = if self.instances.contains_key(id) {
            self.record_capability(Capability::FUNCTION_SPECIALIZATION, &id.to_string());
            loop {
                let name = format!("{}$native{}", id.name, self.next_instance);
                self.next_instance += 1;
                let generated = FunctionId::new(&id.module, &name, id.arity);
                if !self.definitions.contains_key(&generated) {
                    break generated;
                }
            }
        } else {
            id.clone()
        };
        self.instances
            .entry(id.clone())
            .or_default()
            .insert(key.clone(), instance.clone());
        instance
    }

    /// The literal module an argument or receiver holds, when known.
    fn literal_module(&self, expr: &TypedExpr) -> Option<String> {
        match &expr.kind {
            ExprKind::Atom(atom) => Some(atom.clone()),
            ExprKind::Variable(version) => self.stack.last()?.receivers.get(version).cloned(),
            _ => None,
        }
    }

    /// Whether the `@spec` of a function says that it never returns. The
    /// analysis of that function checks it.
    fn declares_no_return(&self, instance: &FunctionId) -> bool {
        let source = instance
            .name
            .split_once("$native")
            .map(|(name, _)| FunctionId::new(&instance.module, name, instance.arity));
        let id = source.as_ref().unwrap_or(instance);
        self.definitions
            .get(id)
            .and_then(|function| Contract::for_function(&function.specs, id).ok()?)
            .is_some_and(|contract| contract.never_returns())
    }

    fn in_module_load(&self) -> bool {
        !self.startup_child
            && self.stack.first().is_some_and(|frame| {
                self.project.startup_phase(&frame.source) == StartupPhase::ModuleLoad
            })
    }

    fn visit(
        &mut self,
        id: &FunctionId,
        inputs: &[TypedExpr],
        call: &Span,
    ) -> Result<(FunctionId, Type), Diagnostic> {
        // A call through a function value can start a nested reduction
        // whose result has nothing to do with the outer accumulator.
        let saved = std::mem::replace(&mut self.hint_base, self.stack.len());
        let result = self.visit_body(id, inputs, call);
        self.hint_base = saved;
        result
    }

    fn visit_body(
        &mut self,
        id: &FunctionId,
        inputs: &[TypedExpr],
        call: &Span,
    ) -> Result<(FunctionId, Type), Diagnostic> {
        let Some(&function) = self.definitions.get(id) else {
            return Err(self.reject("EXN-CALL", format!("no native definition for {id}"), call));
        };
        let with_call_path = |mut diagnostic: Diagnostic| {
            diagnostic.path = self.path(&id.to_string());
            diagnostic
        };
        let contract = Contract::for_function(&function.specs, id).map_err(with_call_path)?;
        if let Some(contract) = &contract {
            contract
                .check_arguments(id, inputs, call, &self.shapes)
                .map_err(with_call_path)?;
        }
        let active: Vec<Vec<TypeKey>> = self
            .instances
            .get(id)
            .map(|instances| {
                instances
                    .iter()
                    .filter(|(_, instance)| self.active.contains_key(*instance))
                    .map(|((layouts, ..), _)| layouts.clone())
                    .collect()
            })
            .unwrap_or_default();
        let mut keyword_positions = Vec::new();
        let mut args: Vec<_> = inputs
            .iter()
            .enumerate()
            .map(|(index, argument)| {
                // Only an apply argument list selects an arity. Widen ordinary
                // data atoms so equal storage layouts still share code.
                if function.apply_args.contains(&index) {
                    let list = self.shapes.parameter(argument.ty);
                    if let ExprKind::List { items, tail: None } = &argument.kind {
                        let head = items
                            .iter()
                            .map(|item| self.shapes.parameter(item.ty))
                            .collect();
                        return self.shapes.fixed_arguments(list, head);
                    }
                    return list;
                }
                // A computed callback must retain its finite set across
                // forwarding functions. Literal receivers already participate
                // in the instance key separately. Keep widening ordinary data.
                if function.specializes_atom(index)
                    && self.literal_module(argument).is_none()
                    && self.shapes.exact_atoms(argument.ty).is_some()
                {
                    return argument.ty;
                }
                if function.literal_params.contains(&index)
                    && ets_projection::registry::match_expression(&self.shapes, argument.ty)
                {
                    return argument.ty;
                }
                if function.registration_params.contains(&index)
                    && let Some(address) = self.shapes.registration_parameter(argument.ty)
                {
                    return address;
                }
                // A load callback can merge keyword options in a helper,
                // then transform individual pairs through a lifted mapper.
                // Keep the finite choices in both functions' instance keys.
                // Recursive state machines also pass atom pairs. Widen
                // changing parameters instead of generating a body per state.
                if self.in_module_load()
                    && self.shapes.has_keyword_atoms(argument.ty)
                    && (self.shapes.is_list_domain(argument.ty)
                        || active.iter().all(|layouts| {
                            let previous = layouts[index].ty();
                            previous.canonical_key() == argument.ty.canonical_key()
                                || !self.shapes.same_repr(previous, argument.ty)
                        }))
                {
                    keyword_positions.push(index);
                    return argument.ty;
                }
                self.call_parameter(id, argument.ty)
            })
            .collect();
        // A recursive call that extends an improper-list argument would make a
        // new instance at every depth. Widen the argument to the improper list
        // of its items, as returns are widened; the call converts its value.
        for (position, arg) in args.iter_mut().enumerate() {
            if extends_argument(&self.shapes, *arg, &active, position) {
                *arg = widen_improper_return(&mut self.shapes, *arg);
            }
        }
        // Preserve literals that affect named calls, lifted captures, or
        // atom patterns in function heads.
        let capture_count = match &function.implementation {
            Some(Implementation::Clauses { captures, .. }) if function.lifted => captures.len(),
            _ => 0,
        };
        let literals: Vec<(usize, String)> = (0..capture_count)
            .chain(
                (capture_count..function.arity).filter(|&index| function.specializes_atom(index)),
            )
            .filter_map(|index| Some((index, self.literal_module(inputs.get(index)?)?)))
            .collect();
        let read_parameters = self.read_parameters(function, inputs);
        let projections = self.registry_parameters(function, inputs);
        // A helper called both at boot and after runtime.exs can dispatch
        // through different adapters with identical argument layouts.
        // Include the root itself so recursion stays in the same instance.
        let root = self.stack.first().map_or(id, |frame| &frame.source);
        let mut key = (
            args.iter().map(|ty| ty.canonical_key()).collect(),
            literals.clone(),
            read_parameters.clone(),
            projections.clone(),
            if self.startup_child {
                StartupPhase::Overlapping
            } else {
                self.project.startup_phase(root)
            },
        );
        // Two calls at each level of a nonrecursive chain can double
        // the set of possible atom combinations. Share the ordinary
        // parameter layouts after sixteen refinements of a signature.
        // A different Rust layout needs a different body anyway.
        const LOAD_SPECIALIZATIONS: usize = 16;
        if !keyword_positions.is_empty()
            && let Some(instances) = self.instances.get(id)
            && instances.len() >= LOAD_SPECIALIZATIONS
            && !instances.contains_key(&key)
            && instances
                .keys()
                .filter(|(layouts, _, _, _, phase)| {
                    *phase == StartupPhase::ModuleLoad
                        && layouts
                            .iter()
                            .zip(&args)
                            .all(|(old, &arg)| self.shapes.same_repr(old.ty(), arg))
                })
                .take(LOAD_SPECIALIZATIONS)
                .count()
                == LOAD_SPECIALIZATIONS
        {
            for index in keyword_positions {
                args[index] = self.call_parameter(id, args[index]);
                key.0[index] = args[index].canonical_key();
            }
        }
        let instance = self.instance_id(id, &key);
        if let Some(lowered) = self.lowered.get(&instance) {
            return Ok((instance, lowered.body.ty));
        }
        if self.active.contains_key(&instance) {
            self.recursive.insert(instance.clone());
            let declared = contract
                .as_ref()
                .and_then(|contract| contract.recursive_result(&mut self.shapes));
            if declared.is_none() {
                self.record_capability(Capability::TAIL_RETURN_INFERRED, "recursive return type");
            }
            if let Some(&layout) = self
                .return_layouts
                .get(id)
                .and_then(|layouts| layouts.get(&key))
            {
                self.record_capability(
                    Capability::RECURSIVE_RETURN_REFINEMENT,
                    "recursive return type",
                );
                return Ok((instance, layout));
            }
            let mut inferred = self.active[&instance].clone();
            if declared.is_none() {
                // Recursive calls have no lowered result yet. Seed their
                // return hints with the same literal receivers that identify
                // this instance, including a directory inside a via tuple.
                for (index, literal) in &literals {
                    if args[*index].is_atom() {
                        args[*index] = self.shapes.atom(literal);
                    }
                }
                let definitions = self.definitions;
                // If a callback closes a cycle, look at the direct calls
                // made by this instance before the next callback. A nested
                // fold may use an entirely different accumulator.
                self.hint_cycle = self.stack[..self.hint_base]
                    .iter()
                    .rposition(|frame| frame.instance == instance);
                let hint = match definitions[id].implementation.as_ref() {
                    Some(Implementation::Direct { params, body }) => {
                        let scope: Vec<_> =
                            params.iter().copied().zip(args.iter().copied()).collect();
                        self.return_hint(body, &id.module, &scope)
                    }
                    // Each clause body sees its variable parameters with the
                    // instance's argument types, so a base clause such as
                    // `loop(0, acc) -> acc` seeds the recursive result.
                    Some(Implementation::Clauses { captures, clauses }) => {
                        let (captured, params) = args.split_at(captures.len().min(args.len()));
                        let mut hints = Vec::new();
                        for clause in clauses {
                            let mut scope: Vec<_> = captures
                                .iter()
                                .copied()
                                .zip(captured.iter().copied())
                                .collect();
                            for (pattern, ty) in clause.patterns.iter().zip(params) {
                                self.return_hint_bindings(pattern, *ty, &mut scope);
                            }
                            hints.extend(self.return_hint(&clause.body, &id.module, &scope));
                        }
                        (!hints.is_empty()).then(|| self.shapes.union(hints))
                    }
                    None => None,
                };
                inferred.extend(hint);
                self.hint_cycle = None;
            }
            let result = declared
                .or_else(|| (!inferred.is_empty()).then(|| self.shapes.union(inferred)))
                .or_else(|| {
                    if let Some(pending) = self.pending_recursive_maps.get(&instance) {
                        return Some(pending.layout);
                    }
                    let pending = self.hint_recursive_map_return(id, &args)?;
                    let result = pending.layout;
                    self.pending_recursive_maps
                        .insert(instance.clone(), pending);
                    Some(result)
                })
                .or_else(|| {
                    if self.catches.direct != Some(self.stack.len()) {
                        return None;
                    }
                    self.catches
                        .provisional
                        .insert(instance.clone(), call.clone());
                    Some(Type::ATOM)
                })
                .ok_or_else(|| {
                    self.reject(
                        "EXN-TYPE-UNRESOLVED",
                        format!("recursive return value of {id} needs a concrete @spec"),
                        call,
                    )
                })?;
            return Ok((instance, result));
        }
        if self.stack.len() == 128 {
            return Err(self.reject(
                "EXN-LIMIT",
                "nested native call layout limit of 128 exceeded",
                call,
            ));
        }
        self.reachability.functions.insert(
            instance.to_string(),
            self.path(&self.reported_function(id).to_string()),
        );
        if let Some(source) = &function.provenance {
            self.reachability
                .original
                .entry(source.clone())
                .or_default()
                .insert(id.to_string());
        }
        // Count an expansion once, in the definition whose body contained it.
        if !function.lifted {
            match &function.original_macro_expansions {
                Some(expansions) if !expansions.is_empty() => {
                    self.reachability
                        .original_macro_expansions
                        .insert(id.to_string(), expansions.clone());
                }
                None => {
                    self.reachability
                        .unmeasured_macro_functions
                        .insert(id.to_string());
                }
                Some(_) => {}
            }
        }
        let receivers = match function.implementation.as_ref() {
            Some(Implementation::Direct { params, .. }) => literals
                .iter()
                .filter_map(|(index, module)| Some((*params.get(*index)?, module.clone())))
                .collect(),
            // Clause parameters are numbered from the top, as in the
            // lowering below; clause patterns then alias them.
            Some(Implementation::Clauses { captures, .. }) => literals
                .iter()
                .map(|(index, module)| {
                    let version = captures
                        .get(*index)
                        .copied()
                        .unwrap_or(u32::MAX - *index as u32);
                    (version, module.clone())
                })
                .collect(),
            None => BTreeMap::new(),
        };
        self.stack.push(CallFrame {
            arguments: args,
            direct: self.stack.len() > self.hint_base,
            started_servers: BTreeSet::new(),
            exports: BTreeSet::new(),
            impossible: BTreeSet::new(),
            read_parameters,
            source: id.clone(),
            instance: instance.clone(),
            entry: call.clone(),
            inspection_options: BTreeMap::new(),
            registry_specs: projections
                .into_iter()
                .map(|(version, ty)| {
                    (
                        version,
                        ets_projection::RegistrySpec::Inline(ty.map(TypeKey::ty)),
                    )
                })
                .collect(),
            receivers,
        });
        self.active.insert(instance.clone(), Vec::new());
        let args = &self.stack.last().unwrap().arguments;
        let implementation = function.implementation.as_ref().ok_or_else(|| {
            self.reject(
                "EXN-CLAUSES",
                format!("{id} needs multiple clauses, guards, or pattern arguments"),
                &function.span,
            )
        })?;
        let (params, mut body) = match implementation {
            Implementation::Direct { params, body } => {
                if params.len() != args.len() {
                    return Err(self.reject(
                        "EXN-INTERNAL",
                        format!("invalid parameter count in {id}"),
                        &function.span,
                    ));
                }
                let params: Vec<_> = params.iter().copied().zip(args.iter().copied()).collect();
                let body = self.expression(body, id, &params)?;
                (params, body)
            }
            Implementation::Clauses { captures, clauses } => {
                if captures.len() > args.len() {
                    return Err(self.reject(
                        "EXN-INTERNAL",
                        "closure has more captures than parameters",
                        &function.span,
                    ));
                }
                let params: Vec<_> = args
                    .iter()
                    .copied()
                    .enumerate()
                    .map(|(index, ty)| {
                        // The frontend's numbered lexical bindings start at zero.
                        let version = captures
                            .get(index)
                            .copied()
                            .unwrap_or(u32::MAX - index as u32);
                        (version, ty)
                    })
                    .collect();
                let subjects: Vec<_> = params[captures.len()..]
                    .iter()
                    .enumerate()
                    .map(|(index, &(version, ty))| TypedExpr {
                        id: format!("{id}.argument.{index}"),
                        span: function.span.clone(),
                        ty,
                        kind: ExprKind::Variable(version),
                    })
                    .collect();
                let source = self.reported_function(id);
                let (ty, kind) = if captures.is_empty()
                    && let Some(folded) = self.bit_population_fold(id, &params, &subjects, clauses)
                {
                    folded
                } else {
                    let mfa = function
                        .function_mfa
                        .as_ref()
                        .filter(|_| !function.lifted)
                        .map(|formatted| {
                            let module =
                                function.module_atom.as_deref().unwrap_or(&function.module);
                            Box::new(FunctionClauseMfa {
                                id: FunctionId::new(module, &function.name, function.arity),
                                formatted: formatted.clone(),
                                attempts: clauses.iter().all(|clause| clause.head.is_some()).then(
                                    || FunctionClauseAttempts {
                                        public: function.public,
                                        total: clauses.len(),
                                        clauses: Vec::new(),
                                    },
                                ),
                            })
                        });
                    let arguments = (self.retains_arguments()
                        && mfa.is_some()
                        && subjects.iter().all(|subject| {
                            can_retain_exception_term(&self.shapes, self.target, subject.ty)
                        }))
                    .then(|| {
                        let element = (!subjects.is_empty())
                            .then(|| self.shapes.union(subjects.iter().map(|subject| subject.ty)));
                        self.shapes.list(element)
                    });
                    self.match_clauses(
                        subjects,
                        clauses,
                        id,
                        &params[..captures.len()],
                        MatchFailure::Function(source, arguments, mfa),
                    )?
                };
                (
                    params,
                    TypedExpr {
                        id: id.to_string(),
                        span: function.span.clone(),
                        ty,
                        kind,
                    },
                )
            }
        };
        if let Some(&ty) = self
            .return_layouts
            .get(id)
            .and_then(|layouts| layouts.get(&key))
            && let Some(Shape::RecursiveList(leaf)) = self.shapes.get(ty)
            && body.ty.canonical_key() != ty.canonical_key()
        {
            let allowed = self.shapes.alternatives(leaf);
            if !self.shapes.is_flattenable_list(body.ty)
                || !flattened_elements(&self.shapes, body.ty)
                    .iter()
                    .all(|ty| self.shapes.contains_repr(allowed, ty))
            {
                return Err(self.reject(
                    "EXN-TYPE-UNRESOLVED",
                    "recursive list result gained an unsupported leaf layout",
                    &body.span,
                ));
            }
            self.record_capability(Capability::RECURSIVE_LIST, "recursive nested list result");
            body = TypedExpr {
                id: format!("{}.recursive-list", body.id),
                span: body.span.clone(),
                ty,
                kind: ExprKind::RecursiveList(Box::new(body)),
            };
        }
        // A fixed improper suffix remains a cons chain in the base
        // clause. The recursive clause returns the same terminal with
        // a variable-length prefix. Convert the base result as well,
        // but only after checking that the entire new body still
        // widens to exactly the layout used by the recursive call.
        if let Some(&ty) = self
            .return_layouts
            .get(id)
            .and_then(|layouts| layouts.get(&key))
            && body.ty.canonical_key() != ty.canonical_key()
            && (self.shapes.fold_cons(ty, body.ty).canonical_key() == ty.canonical_key()
                || (extends_recursive_tail(&body, &instance)
                    && widen_improper_return(&mut self.shapes, body.ty).canonical_key()
                        == ty.canonical_key()))
        {
            body = TypedExpr {
                id: format!("{}.improper-list", body.id),
                span: body.span.clone(),
                ty,
                kind: ExprKind::WidenImproperList(Box::new(body)),
            };
        }
        if let Some(recursive) = self.pending_recursive_maps.remove(&instance) {
            body = self.bind_recursive_map_return(body, recursive)?;
        }
        let ty = body.ty;
        let origin = self.stack_origin();
        if let Some(contract) = &contract {
            contract
                .check_result(id, &body, &self.shapes, &|target| {
                    *target == instance || self.declares_no_return(target)
                })
                .map_err(|diagnostic| self.with_path(diagnostic))?;
        }
        #[cfg(feature = "independent")]
        self.remember_returned_projection(&instance, &body);
        let frame = self.stack.pop().expect("the active function");
        self.active.remove(&instance);
        let direct_float_frame = function.direct_float_frame.filter(|frame| {
            matches!(&body.kind, ExprKind::FloatBinary(operation, left, right)
                if left.ty.is_float() && right.ty.is_float()
                    && (matches!(frame, DirectFloatFrame::Bare) || *operation == FloatOp::Multiply))
        });
        let beam_proves_no_return =
            body.diverges() && self.beam_proves_function(id, &frame.impossible);
        self.lowered.insert(
            instance.clone(),
            LoweredFunction {
                beam_proves_no_return,
                native_keyword_fetch: function.native_keyword_fetch(),
                native_map_into: function.native_helper
                    && function.module == "ExNative.Native.CollectionInto"
                    && matches!(function.name.as_str(), "enum_into" | "enum_into_protocol")
                    && matches!(function.arity, 2 | 3),
                native_keyword_put: function.native_helper
                    && function.module == "Keyword"
                    && function.name == "put"
                    && function.arity == 3,
                native_map_pop: function.native_helper
                    && function.module == "Map"
                    && function.name == "pop"
                    && matches!(function.arity, 2 | 3),
                native_helper: function.native_helper,
                span: function.span.clone(),
                origin,
                native_frame_file: function
                    .native_frame_file
                    .clone()
                    .filter(|_| !function.lifted),
                origin_verified: !function.lifted || function.stack_origin.is_some(),
                direct_float_frame,
                params,
                body,
                tail: FunctionTail::Ordinary,
            },
        );
        Ok((instance, ty))
    }

    fn seed_return(&mut self, id: &FunctionId, hint: Type) {
        if let Some(frame) = self.stack.last().filter(|frame| &frame.source == id) {
            self.active
                .get_mut(&frame.instance)
                .expect("active function frame")
                .push(hint);
        }
    }

    fn return_hint(&mut self, expr: &Expr, module: &str, scope: &[(u32, Type)]) -> Option<Type> {
        match &expr.node {
            Node::Atom { value, .. } => Some(self.shapes.atom(value)),
            Node::Integer { .. } => Some(Type::Integer),
            Node::Float { .. } => Some(Type::Float),
            Node::Binary { .. } => Some(Type::Binary),
            Node::Bitstring { .. } => Some(Type::Bitstring),
            Node::List { items, tail: None } => {
                let elements = items
                    .iter()
                    .map(|item| self.return_hint(item, module, scope))
                    .collect::<Option<Vec<_>>>()?;
                let element = (!elements.is_empty()).then(|| self.shapes.union(elements));
                Some(self.shapes.list(element))
            }
            Node::List {
                items,
                tail: Some(tail),
            } => {
                let tail = self.return_hint(tail, module, scope)?;
                let tail_element = self.shapes.list_element(tail)?;
                let mut elements = items
                    .iter()
                    .map(|item| self.return_hint(item, module, scope))
                    .collect::<Option<Vec<_>>>()?;
                elements.extend(tail_element);
                let element = (!elements.is_empty()).then(|| self.shapes.union(elements));
                Some(self.shapes.list(element))
            }
            Node::Tuple { items } => {
                let fields = items
                    .iter()
                    .map(|item| self.return_hint(item, module, scope))
                    .collect::<Option<Vec<_>>>()?;
                Some(self.shapes.tuple(fields))
            }
            Node::Map { entries } => {
                if entries.is_empty() {
                    return Some(self.shapes.map(None));
                }
                let mut keys = Vec::with_capacity(entries.len());
                let mut values = Vec::with_capacity(entries.len());
                for (key, value) in entries {
                    let key = self.return_hint(key, module, scope)?;
                    if !self.shapes.is_map_key(key) {
                        return None;
                    }
                    keys.push(key);
                    values.push(self.return_hint(value, module, scope)?);
                }
                let fields = (self.shapes.union(keys), self.shapes.union(values));
                Some(self.shapes.map(Some(fields)))
            }
            Node::MapUpdate { map, key, value } => {
                let map = self.return_hint(map, module, scope)?;
                let key = self.return_hint(key, module, scope)?;
                let value = self.return_hint(value, module, scope)?;
                let entries = self.map_layouts(map)?;
                Some(self.map_insert_layout(entries, key, value))
            }
            Node::MapUpdateBatch { map, entries, .. } => {
                let mut layout = self.return_hint(map, module, scope)?;
                for (key, value) in entries {
                    let key = self.return_hint(key, module, scope)?;
                    let value = self.return_hint(value, module, scope)?;
                    layout = self.map_insert_layout(self.map_layouts(layout)?, key, value);
                }
                Some(layout)
            }
            Node::Variable { version } => scope
                .iter()
                .find_map(|(binding, ty)| (*binding == *version).then_some(*ty)),
            Node::Block { .. } => {
                let mut scope = scope.to_vec();
                let result = self.return_hint_site(expr, module, &mut scope)?;
                self.return_hint(result, module, &scope)
            }
            Node::Assignment { value, .. } => self.return_hint(value, module, scope),
            Node::Case { clauses, .. } => {
                self.join_return_hints(clauses.iter().map(|clause| &clause.body), module, scope)
            }
            Node::Receive {
                clauses, timeout, ..
            } => {
                let bodies = clauses
                    .iter()
                    .map(|clause| &clause.body)
                    .chain(timeout.iter().map(|(_, body)| body.as_ref()));
                self.join_return_hints(bodies, module, scope)
            }
            Node::Cond { entries } => {
                self.join_return_hints(entries.iter().map(|(_, body)| body), module, scope)
            }
            Node::With {
                success, otherwise, ..
            } => {
                let expressions = std::iter::once(success.as_ref())
                    .chain(otherwise.iter().flatten().map(|clause| &clause.body));
                self.join_return_hints(expressions, module, scope)
            }
            Node::Call {
                module: target,
                name,
                args,
            } => {
                let id = FunctionId::new(target.as_deref().unwrap_or(module), name, args.len());
                if let ("Enum", "reduce", [_, seed, _]) =
                    (id.module.as_str(), id.name.as_str(), args.as_slice())
                    && !self.definitions.contains_key(&id)
                {
                    return self.return_hint(seed, module, scope);
                }
                // Appending and reversing proper lists keep their elements,
                // as in `rest ++ :lists.reverse(acc)` at an accumulator's
                // base clause.
                let lists = match (id.module.as_str(), id.name.as_str(), args.as_slice()) {
                    ("erlang" | "Kernel", "++", [left, right])
                    | ("lists", "reverse", [left, right]) => Some(vec![left, right]),
                    ("lists", "reverse", [list]) | ("Enum", "reverse", [list]) => Some(vec![list]),
                    _ => None,
                };
                if let Some(lists) = lists {
                    let mut elements = Vec::new();
                    for list in lists {
                        let hint = self.return_hint(list, module, scope)?;
                        for &member in self.shapes.alternatives(&hint) {
                            elements.extend(self.shapes.list_element(member)?);
                        }
                    }
                    let element = (!elements.is_empty()).then(|| self.shapes.union(elements));
                    return Some(self.shapes.list(element));
                }
                // A state transition can forward to an earlier specialization.
                // Skip frames whose parameters cannot accept this call.
                if !self.stack.iter().any(|frame| frame.source == id) {
                    return None;
                }
                let arguments: Vec<_> = args
                    .iter()
                    .map(|arg| self.return_hint(arg, module, scope))
                    .collect();
                let accepts = |frame: &&CallFrame| {
                    frame.source == id
                        && arguments.iter().zip(&frame.arguments).all(|(arg, &ty)| {
                            arg.is_none_or(|arg| self.shapes.may_match_exactly(arg, ty))
                        })
                };
                let frame = if let Some(start) = self.hint_cycle {
                    self.stack[start + 1..]
                        .iter()
                        .take_while(|frame| frame.direct)
                        .find(accepts)?
                } else {
                    // Older specializations may still have an empty accumulator.
                    self.stack[self.hint_base..].iter().rev().find(accepts)?
                };
                let hints = &self.active[&frame.instance];
                (!hints.is_empty()).then(|| self.shapes.union(hints.iter().copied()))
            }
            _ => None,
        }
    }

    fn return_hint_site<'expr>(
        &mut self,
        expr: &'expr Expr,
        module: &str,
        scope: &mut Vec<(u32, Type)>,
    ) -> Option<&'expr Expr> {
        if let Node::Block { items } = &expr.node {
            let (result, bindings) = items.split_last()?;
            for item in bindings {
                if let Node::Assignment { pattern, value } = &item.node
                    && let Some(ty) = self.return_hint(value, module, scope)
                {
                    self.return_hint_bindings(pattern, ty, scope);
                }
            }
            self.return_hint_site(result, module, scope)
        } else {
            Some(expr)
        }
    }

    fn hint_recursive_map_return(
        &mut self,
        id: &FunctionId,
        arguments: &[Type],
    ) -> Option<RecursiveMapReturn> {
        if self.target != Target::Native {
            return None;
        }
        let definition = self.definitions[id];
        let mut scope = Vec::new();
        let body = match definition.implementation.as_ref()? {
            Implementation::Direct { params, body } => {
                scope.extend(params.iter().copied().zip(arguments.iter().copied()));
                body
            }
            Implementation::Clauses { captures, clauses } if captures.is_empty() => {
                let [clause] = clauses.as_slice() else {
                    return None;
                };
                for (pattern, &ty) in clause.patterns.iter().zip(arguments) {
                    self.return_hint_bindings(pattern, ty, &mut scope);
                }
                &clause.body
            }
            _ => return None,
        };
        let result = self.return_hint_site(body, &id.module, &mut scope)?;
        let Node::Tuple { items } = &result.node else {
            return None;
        };
        let mut layouts = Vec::with_capacity(items.len());
        let mut map = None;
        for (field, item) in items.iter().enumerate() {
            if let Some(ty) = self.return_hint(item, &id.module, &scope) {
                layouts.push(Some(ty));
            } else if matches!(item.node, Node::Map { .. }) && map.is_none() {
                map = Some(field);
                layouts.push(None);
            } else {
                return None;
            }
        }
        let field = map?;
        let variable = self
            .shapes
            .reserve_recursive_map(id.clone(), arguments.to_vec(), field);
        let layout = self.shapes.tuple(
            layouts
                .into_iter()
                .map(|layout| layout.unwrap_or(variable))
                .collect(),
        );
        Some(RecursiveMapReturn {
            layout,
            field,
            variable,
        })
    }

    fn bind_recursive_map_return(
        &mut self,
        value: TypedExpr,
        recursive: RecursiveMapReturn,
    ) -> Result<TypedExpr, Diagnostic> {
        let compatible = match (self.shapes.get(value.ty), self.shapes.get(recursive.layout)) {
            (Some(Shape::Tuple(actual)), Some(Shape::Tuple(expected)))
                if actual.len() == expected.len() =>
            {
                actual
                    .iter()
                    .zip(expected)
                    .enumerate()
                    .all(|(index, (actual, expected))| {
                        index == recursive.field || self.shapes.same_repr(*actual, *expected)
                    })
                    .then_some(actual[recursive.field])
            }
            _ => None,
        };
        if compatible.is_none_or(|map| {
            self.shapes.contains_foreign_handle(map)
                || !self.shapes.bind_recursive_map(recursive.variable, map)
        }) {
            return Err(self.reject(
                "EXN-TYPE-UNRESOLVED",
                "recursive map result did not match its inferred tuple layout",
                &value.span,
            ));
        }
        self.record_capability(
            Capability::RECURSIVE_MAP_RETURN,
            "typed recursive map result",
        );
        Ok(TypedExpr {
            id: format!("{}.recursive-map", value.id),
            span: value.span.clone(),
            ty: recursive.layout,
            kind: ExprKind::RecursiveMapReturn {
                value: Box::new(value),
                field: recursive.field,
            },
        })
    }

    fn return_hint_bindings(
        &mut self,
        pattern: &Pattern,
        layout: Type,
        scope: &mut Vec<(u32, Type)>,
    ) {
        match &pattern.node {
            PatternNode::Alias { left, right } => {
                self.return_hint_bindings(left, layout, scope);
                self.return_hint_bindings(right, layout, scope);
            }
            PatternNode::Variable {
                version: Some(version),
            } => scope.push((*version, layout)),
            PatternNode::Tuple { items } => {
                let tag = pattern::tuple_head_tag(pattern).map(|(_, tag)| tag);
                let rows: Vec<_> = self
                    .shapes
                    .alternatives(&layout)
                    .iter()
                    .filter_map(|&ty| {
                        let Shape::Tuple(fields) = self.shapes.get(ty)? else {
                            return None;
                        };
                        (fields.len() == items.len()
                            && tag
                                .is_none_or(|tag| self.shapes.may_have_tuple_tag(layout, ty, tag)))
                        .then(|| fields.clone())
                    })
                    .collect();
                if rows.is_empty() {
                    return;
                }
                for (index, item) in items.iter().enumerate() {
                    let ty = self.shapes.union(rows.iter().map(|fields| fields[index]));
                    self.return_hint_bindings(item, ty, scope);
                }
            }
            _ => {}
        }
    }

    fn join_return_hints<'a>(
        &mut self,
        expressions: impl Iterator<Item = &'a Expr>,
        module: &str,
        scope: &[(u32, Type)],
    ) -> Option<Type> {
        let hints: Vec<_> = expressions
            .filter_map(|expr| self.return_hint(expr, module, scope))
            .collect();
        (!hints.is_empty()).then(|| self.shapes.union(hints))
    }

    fn expression(
        &mut self,
        expr: &Expr,
        caller: &FunctionId,
        params: &[(u32, Type)],
    ) -> Result<TypedExpr, Diagnostic> {
        let unsupported = |description: &str| {
            self.reject(
                "EXN-UNSUPPORTED",
                format!("{description} has no native lowering in this milestone"),
                &expr.span,
            )
        };
        let (ty, kind) = match &expr.node {
            Node::Atom {
                value,
                inspected,
                ansi,
            } => {
                if !value.is_ascii() {
                    // The KeyError hint segments atom names into graphemes.
                    self.record_capability(Capability::UNICODE_ATOM, value);
                }
                if let Some(color) = ansi {
                    self.ansi_inspections
                        .entry(value.clone())
                        .or_insert_with(|| color.clone());
                }
                if let Some(rendered) = inspected
                    && !self.atom_inspections.contains_key(value)
                {
                    self.atom_inspections
                        .insert(value.clone(), rendered.clone());
                }
                (self.shapes.atom(value), ExprKind::Atom(value.clone()))
            }
            Node::Integer { decimal } => {
                let digits = decimal.strip_prefix('-').unwrap_or(decimal);
                if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
                    return Err(self.reject(
                        "EXN-INTERNAL",
                        "invalid decimal integer from the frontend",
                        &expr.span,
                    ));
                }
                let kind = match decimal.parse() {
                    Ok(value) => ExprKind::Integer(value),
                    Err(_) => ExprKind::LargeInteger(decimal.clone()),
                };
                (Type::Integer, kind)
            }
            Node::Binary { hex } => {
                let data = decode_hex(hex).ok_or_else(|| {
                    self.reject(
                        "EXN-INTERNAL",
                        "invalid binary literal from the frontend",
                        &expr.span,
                    )
                })?;
                (Type::Binary, ExprKind::Binary(data))
            }
            Node::RegexProgram {
                source,
                options,
                exported,
            } => {
                let source = decode_hex(source).ok_or_else(|| {
                    self.reject("EXN-INTERNAL", "invalid regex source encoding", &expr.span)
                })?;
                self.record_capability(Capability::REGEX, "portable regex literal");
                (
                    self.shapes.regex_program(),
                    ExprKind::RegexProgram {
                        source,
                        options: options.clone(),
                        exported: *exported,
                    },
                )
            }
            Node::Variable { version } => {
                let ty = params
                    .iter()
                    .find_map(|(binding, ty)| (binding == version).then_some(*ty))
                    .ok_or_else(|| unsupported("local binding"))?;
                // A specialized parameter can itself be the result of
                // an identity helper. Keep its known value in the return
                // type even when the storage layout accepts any atom.
                let ty = if ty.is_atom()
                    && let Some(name) = self
                        .stack
                        .last()
                        .and_then(|frame| frame.receivers.get(version))
                {
                    self.shapes.atom(name)
                } else {
                    ty
                };
                (ty, ExprKind::Variable(*version))
            }
            Node::Block { items }
                if items
                    .iter()
                    .any(|item| matches!(item.node, Node::Assignment { .. })) =>
            {
                self.binding_block(items, caller, params)?
            }
            Node::Assignment { .. } => {
                self.binding_block(std::slice::from_ref(expr), caller, params)?
            }
            Node::Block { items } => {
                // Items after one that always raises never run.
                let mut lowered = Vec::with_capacity(items.len());
                for (index, item) in items.iter().enumerate() {
                    let item = self.expression(item, caller, params)?;
                    if index + 1 < items.len() && item.diverges() {
                        lowered.push(self.before_rest(item));
                        break;
                    }
                    lowered.push(item);
                }
                let items = lowered;
                let ty = items.last().map_or(Type::ATOM, |item| item.ty);
                (ty, ExprKind::Block(items))
            }
            Node::Case { subject, clauses } => self.case(subject, clauses, caller, params)?,
            Node::Receive {
                clauses,
                timeout,
                beam_timeout_span,
            } => self.receive(
                expr,
                clauses,
                timeout.as_ref(),
                beam_timeout_span.as_ref(),
                caller,
                params,
            )?,
            Node::Cond { entries } => {
                let mut clauses = Vec::with_capacity(entries.len());
                for (condition, body) in entries {
                    clauses.push((
                        self.expression(condition, caller, params)?,
                        self.expression(body, caller, params)?,
                    ));
                }
                if clauses.is_empty() {
                    return Err(self.reject("EXN-INTERNAL", "missing cond clauses", &expr.span));
                }
                let returns: Vec<_> = clauses
                    .iter()
                    .filter(|(_, body)| !body.diverges())
                    .map(|(_, body)| (body.ty, body.first_tuple_atom()))
                    .collect();
                let ty = if returns.is_empty() {
                    Type::ATOM
                } else {
                    self.shapes.union_with_tags(returns)
                };
                self.record_capability(Capability::COND, "cond");
                (ty, ExprKind::Cond(clauses))
            }
            Node::With { .. } => self.with_expression(expr, caller, params)?,
            Node::Stacktrace => {
                if self.caught_stack_depth != Some(self.stack.len()) {
                    return Err(self.reject(
                        "EXN-UNSUPPORTED",
                        "__STACKTRACE__ needs a catch or rescue in the current function",
                        &expr.span,
                    ));
                }
                self.stacktrace_requested = true;
                let layout = self
                    .caught_stack_layout
                    .unwrap_or_else(|| self.source_stack_layout(Type::Integer).0);
                (layout, ExprKind::TryStacktrace { stop_before: None })
            }
            Node::Try { .. } => self.try_expression(expr, caller, params)?,
            Node::Raise {
                message,
                error_info,
            } => {
                let message = self.expression(message, caller, params)?;
                if message.ty.is_binary() {
                    self.record_capability(Capability::RAISE, "raise RuntimeError");
                    let kind = if *error_info {
                        RaiseKind::Runtime
                    } else {
                        RaiseKind::ExplicitRuntime
                    };
                    (
                        Type::ATOM,
                        ExprKind::Raise(kind, Box::new(message), self.source_origin()),
                    )
                } else {
                    // raise/1 with an exception struct, such as raise %Overdrawn{},
                    // raises that struct through Kernel.Utils.raise/1.
                    let span = message.span.clone();
                    match self.exception_struct_raise_with_info(message, &span, *error_info)? {
                        Ok(lowered) => lowered,
                        Err(message) => {
                            return Err(self.reject(
                                "EXN-TYPE",
                                "native raise requires a binary RuntimeError message or an exception struct",
                                &message.span,
                            ));
                        }
                    }
                }
            }
            Node::EnumerableDelegate { source, domain } => {
                let source = self.expression(source, caller, params)?;
                if !self.supports_enumerable_domain(source.ty, *domain) {
                    return Err(self.reject(
                        "EXN-PROTOCOL",
                        "delegated Enumerable reducer received an incompatible source type",
                        &source.span,
                    ));
                }
                (source.ty, source.kind)
            }
            Node::For {
                steps,
                result,
                source_reducer,
            } => self.comprehension(steps, result, source_reducer.as_deref(), caller, params)?,
            Node::Call { module, name, args } => {
                return self.call(expr, caller, params, module.as_deref(), name, args);
            }
            Node::FunctionRef {
                module,
                module_atom,
                name,
                arity,
                inspected,
            } => {
                let owner = module_atom
                    .as_deref()
                    .map(|atom| self.project.module_id(atom));
                let target = FunctionId::new(
                    owner
                        .as_deref()
                        .or(module.as_deref())
                        .unwrap_or(&caller.module),
                    name,
                    *arity,
                );
                self.record_capability(Capability::FUNCTION_CAPTURE, &target.to_string());
                let ty =
                    self.shapes
                        .captured_function(target, module.is_some(), module_atom.as_deref());
                if !self.shapes.register_function_metadata(
                    ty,
                    inspected.as_deref(),
                    module_atom.as_deref(),
                ) {
                    return Err(self.reject(
                        "EXN-CALL",
                        "ambiguous external function identity",
                        &expr.span,
                    ));
                }
                (ty, ExprKind::FunctionRef)
            }
            Node::Closure {
                name,
                arity,
                captures,
            } => {
                let captures = self.collection_items(captures, caller, params)?;
                let target = FunctionId::new(&caller.module, name, arity + captures.len());
                self.record_capability(Capability::CLOSURE, "anonymous function");
                let literals = captures
                    .iter()
                    .enumerate()
                    .filter_map(|(index, capture)| {
                        self.literal_module(capture).map(|atom| (index, atom))
                    })
                    .collect();
                let ty = self.shapes.closure(
                    target,
                    captures.iter().map(|capture| capture.ty).collect(),
                    literals,
                );
                (ty, ExprKind::Tuple(captures))
            }
            Node::Invoke { callee, args } => self.invoke(expr, callee, args, caller, params)?,
            Node::DynamicCall {
                receiver,
                name,
                arity,
                args,
            } => {
                let target = self.expression(receiver, caller, params)?;
                #[cfg(feature = "independent")]
                self.check_configured_operand(&target)?;
                if let Some(module) = self.known_dispatch_atom(&target) {
                    if self.receiver_conflict(&module, name, args.len())
                        || self.absent_variable_receiver(&target, &module)
                            && FunctionId::new(
                                self.project.module_id(&module).as_ref(),
                                name,
                                args.len(),
                            )
                            .adapter()
                            .is_none()
                    {
                        let arguments = self.collection_items(args, caller, params)?;
                        let operands = std::iter::once(target).chain(arguments).collect();
                        self.dispatch_external_call(operands, 1, name, vec![], &expr.span)?
                    } else {
                        let module = self.project.module_id(&module).into_owned();
                        self.record_capability(
                            Capability::LITERAL_MODULE_CALL,
                            &format!("{module}.{name}/{arity}"),
                        );
                        let mut call =
                            self.call(expr, caller, params, Some(&module), name, args)?;
                        if matches!(target.kind, ExprKind::Atom(_))
                            || (matches!(target.kind, ExprKind::Variable(_))
                                && self.env.cells.is_empty())
                        {
                            return Ok(call);
                        }
                        // A computed owner runs once before the call arguments.
                        call.id.push_str(".dispatch");
                        self.single_module_dispatch(vec![target], call)
                    }
                } else {
                    let checked = matches!(target.kind, ExprKind::Variable(version)
                    if self.stack.last().is_some_and(|frame|
                        frame.exports.contains(&(version, name.clone(), *arity))));
                    if !checked || *arity != args.len() {
                        return Err(self.reject(
                        "EXN-TYPE-UNRESOLVED",
                        format!("call to {name}/{arity} needs a statically resolved module. Use a direct module call"),
                        &expr.span,
                    ));
                    }
                    let arguments = self.collection_items(args, caller, params)?;
                    let function = TypedExpr {
                        id: format!("{}.checked_name", expr.id),
                        ty: self.shapes.atom(name),
                        kind: ExprKind::Atom(name.clone()),
                        span: expr.span.clone(),
                    };
                    self.apply_runtime_module(target, function, name, arguments, &expr.span)?
                }
            }
            Node::List { items, tail } => {
                let items = self.collection_items(items, caller, params)?;
                let tail = tail
                    .as_deref()
                    .map(|value| self.expression(value, caller, params))
                    .transpose()?;
                let count = items.len();
                match self.unless_raises(items.into_iter().chain(tail).collect()) {
                    Ok(mut items) => {
                        let tail = items.split_off(count).pop().map(Box::new);
                        self.list_literal(items, tail)?
                    }
                    Err(statements) => Self::raising(statements),
                }
            }
            Node::Tuple { items } => {
                let items = self.collection_items(items, caller, params)?;
                match self.unless_raises(items) {
                    Ok(items) => {
                        self.record_capability(Capability::TYPED_TUPLE, "tuple literal");
                        let ty = self.tuple_literal_layout(caller, &items);
                        (ty, ExprKind::Tuple(items))
                    }
                    Err(statements) => Self::raising(statements),
                }
            }
            Node::Map { entries } => {
                let mut typed = Vec::with_capacity(entries.len());
                for (key, value) in entries {
                    let key = self.expression(key, caller, params)?;
                    let value = self.expression(value, caller, params)?;
                    self.require_map_key(key.ty, "map keys", &key.span)?;
                    typed.push((key, value));
                }
                if typed
                    .iter()
                    .any(|(key, _)| matches!(&key.kind, ExprKind::Atom(name) if name=="id"))
                {
                    for (key, value) in &mut typed {
                        if matches!(&key.kind, ExprKind::Atom(name) if name=="start") {
                            self.retain_start_arity(caller, value);
                        }
                    }
                }
                let fields = if typed.is_empty() {
                    None
                } else {
                    let keys = self.shapes.union(typed.iter().map(|(key, _)| key.ty));
                    let values = self
                        .shapes
                        .map_value_union(typed.iter().map(|(_, value)| value.ty));
                    Some((keys, values))
                };
                self.record_capability(Capability::TYPED_MAP, "map literal");
                let atoms = typed
                    .iter()
                    .map(|(key, field)| {
                        let ExprKind::Atom(name) = &key.kind else {
                            return None;
                        };
                        Some((name.clone(), field.ty))
                    })
                    .collect::<Option<_>>();
                let distinct_float_keys = fields.is_some_and(|(key, _)| key.is_float()) && {
                    let mut keys = BTreeSet::new();
                    typed.iter().all(|(key, _)| {
                        let ExprKind::Float(bits) = key.kind else {
                            return false;
                        };
                        let value = f64::from_bits(bits);
                        value.is_finite() && keys.insert(if value == 0.0 { 0 } else { bits })
                    })
                };
                let layout = self.shapes.map_literal(fields, atoms, distinct_float_keys);
                (self.configured_map(layout, &typed), ExprKind::Map(typed))
            }
            Node::MapUpdate { map, key, value } => {
                let map = self.expression(map, caller, params)?;
                let key = self.expression(key, caller, params)?;
                let value = self.expression(value, caller, params)?;
                let update = self.strict_map_update(map, key, value)?;
                self.record_capability(Capability::TYPED_MAP, "map update");
                self.record_capability(Capability::MAP_UPDATE, "map update");
                update
            }
            Node::MapUpdateBatch {
                map,
                entries,
                order,
            } => {
                let mut subjects = Vec::with_capacity(1 + 2 * entries.len());
                subjects.push(self.expression(map, caller, params)?);
                for (key, value) in entries {
                    subjects.push(self.expression(key, caller, params)?);
                    subjects.push(self.expression(value, caller, params)?);
                }
                self.lower_map_update_batch(expr, subjects, order)?
            }
            Node::AtomWords { value } => {
                let value = self.expression(value, caller, params)?;
                if !value.ty.is_binary() {
                    return Err(self.reject(
                        "EXN-TYPE",
                        "atom word sigils require a binary",
                        &value.span,
                    ));
                }
                self.record_capability(
                    Capability::FINITE_ATOM_WORDS,
                    "interpolated atom word sigil",
                );
                (
                    self.shapes.list(Some(Type::ATOM)),
                    ExprKind::AtomWords(Box::new(value)),
                )
            }
            Node::Struct {
                module,
                fields,
                declared,
                inspection,
            } => {
                if let Some(inspection) = inspection {
                    self.shapes
                        .register_struct_inspection(module, inspection.clone());
                }
                let values = fields
                    .iter()
                    .map(|(field, value)| Ok((field, self.expression(value, caller, params)?)))
                    .collect::<Result<Vec<_>, Diagnostic>>()?;
                let layout: BTreeMap<_, _> = values
                    .iter()
                    .map(|(field, value)| ((*field).clone(), value.ty))
                    .collect();
                let layout: Vec<_> = layout.into_iter().collect();
                let iso_inspection = has_iso_calendar_inspection(module, &values);
                let values = values
                    .into_iter()
                    .map(|(field, value)| {
                        let index = layout
                            .binary_search_by(|(name, _)| name.cmp(field))
                            .expect("declared struct field");
                        (index, value)
                    })
                    .collect();
                let ty = self.shapes.struct_type_with_iso_inspection(
                    module.clone(),
                    layout,
                    declared,
                    iso_inspection,
                );
                self.record_capability(Capability::TYPED_STRUCT, "struct literal");
                (ty, ExprKind::Struct(values))
            }
            Node::Field { receiver, name } => {
                let value = self.expression(receiver, caller, params)?;
                self.dot_field(value, name, &expr.span)?
            }
            Node::Float { bits } => {
                let bits = u64::from_str_radix(bits, 16).map_err(|_| {
                    self.reject(
                        "EXN-INTERNAL",
                        "invalid float encoding from the frontend",
                        &expr.span,
                    )
                })?;
                if !f64::from_bits(bits).is_finite() {
                    return Err(self.reject(
                        "EXN-INTERNAL",
                        "nonfinite float from the frontend",
                        &expr.span,
                    ));
                }
                (Type::Float, ExprKind::Float(bits))
            }
            Node::BitBuild { segments } => self.bit_build(segments, caller, params)?,
            Node::Bitstring { bit_length, hex } => {
                let remainder = bit_length % 8;
                let bytes = decode_hex(hex)
                    .filter(|bytes| {
                        remainder != 0
                            && bytes.len() == bit_length.div_ceil(8)
                            && bytes
                                .last()
                                .is_some_and(|byte| byte.trailing_zeros() as usize >= 8 - remainder)
                    })
                    .ok_or_else(|| {
                        self.reject(
                            "EXN-INTERNAL",
                            "invalid bitstring literal from frontend",
                            &expr.span,
                        )
                    })?;
                self.record_capability(Capability::BIT_SEGMENTS, "bitstring literal");
                (
                    Type::Bitstring,
                    ExprKind::Bitstring {
                        bytes,
                        bits: *bit_length,
                    },
                )
            }
            Node::Unsupported { description } => {
                if description.starts_with("special form receive/") {
                    return Err(self.actor_error("receive", &expr.span));
                }
                return Err(unsupported(description));
            }
        };
        Ok(TypedExpr {
            id: expr.id.clone(),
            span: expr.span.clone(),
            ty,
            kind,
        })
    }

    fn dot_field(
        &mut self,
        value: TypedExpr,
        name: &str,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let alternatives = self.shapes.alternatives(&value.ty);
        let mut members = Vec::with_capacity(alternatives.len());
        let mut values = Vec::new();
        let mut missing_maps = Vec::new();
        let mut nonmaps = Vec::new();
        for &member in alternatives {
            let access = match self.shapes.get(member) {
                Some(Shape::Struct { module, fields, .. }) => {
                    let field = if name == "__struct__" {
                        Some(Type::ATOM)
                    } else {
                        fields
                            .binary_search_by(|(field, _)| field.as_str().cmp(name))
                            .ok()
                            .map(|index| fields[index].1)
                    };
                    if let Some(field) = field {
                        values.push(field);
                        DotFieldAccess::Struct
                    // Each rescue specialization has a concrete type, even
                    // when the same handler can receive another exception.
                    // Missing fields on those values raise KeyError at runtime.
                    } else if alternatives.len() == 1
                        && !fields.iter().any(|(key, _)| key == "__exception__")
                    {
                        return Err(self.reject(
                            "EXN-FIELD",
                            format!("{module} has no field .{name}"),
                            span,
                        ));
                    } else {
                        missing_maps.push(member);
                        DotFieldAccess::Missing
                    }
                }
                Some(Shape::Map(Some((domain, storage)), known))
                    if self.shapes.overlaps(*domain, Type::ATOM) =>
                {
                    let field = known
                        .as_ref()
                        .map_or(Some(*storage), |fields| fields.get(name).copied());
                    if let Some(field) = field {
                        let present = known.is_some() && !self.shapes.has_partial_fields(value.ty);
                        if !present {
                            missing_maps.push(member);
                        }
                        values.push(field);
                        DotFieldAccess::Map {
                            field: MapFieldAccess::Map {
                                domain: *domain,
                                storage: *storage,
                                field,
                            },
                            present,
                        }
                    } else {
                        missing_maps.push(member);
                        DotFieldAccess::Missing
                    }
                }
                Some(Shape::Map(..)) => {
                    missing_maps.push(member);
                    DotFieldAccess::Missing
                }
                _ => {
                    nonmaps.push(member);
                    DotFieldAccess::BadMap
                }
            };
            members.push(access);
        }
        let result = if values.is_empty() {
            Type::ATOM
        } else {
            self.shapes.union(values)
        };
        if members
            .iter()
            .all(|member| matches!(member, DotFieldAccess::Struct))
        {
            return Ok((
                result,
                ExprKind::Project {
                    value: Box::new(value),
                    projection: Projection::StructField(name.into()),
                },
            ));
        }
        let missing = (!missing_maps.is_empty()).then(|| {
            let map = self.shapes.union(missing_maps);
            let pair = self.shapes.tuple(vec![Type::ATOM, map]);
            DotFieldFailure { map, pair }
        });
        let bad_map = (!nonmaps.is_empty()).then(|| self.shapes.union(nonmaps));
        self.record_capability(Capability::MAP_DOT_FIELD, "dot field access");
        if missing.is_some() || bad_map.is_some() {
            self.record_capability(Capability::DOT_FIELD_ERRORS, "dot field access");
        }
        if missing.is_some() {
            self.record_capability(Capability::DOT_FIELD_MISSING, "dot field access");
        }
        Ok((
            result,
            ExprKind::MapField {
                value: Box::new(value),
                name: name.into(),
                members,
                missing,
                bad_map,
            },
        ))
    }

    fn collection_items(
        &mut self,
        items: &[Expr],
        caller: &FunctionId,
        params: &[(u32, Type)],
    ) -> Result<Vec<TypedExpr>, Diagnostic> {
        items
            .iter()
            .map(|item| self.expression(item, caller, params))
            .collect()
    }

    fn record_capability(&mut self, capability: Capability, operation: &str) {
        let path = self.path(operation);
        self.reachability
            .capabilities
            .entry(capability)
            .or_insert_with(|| path.into_iter().chain([capability.into()]).collect());
    }

    fn call(
        &mut self,
        expr: &Expr,
        caller: &FunctionId,
        params: &[(u32, Type)],
        module: Option<&str>,
        name: &str,
        args: &[Expr],
    ) -> Result<TypedExpr, Diagnostic> {
        let id = FunctionId::new(module.unwrap_or(&caller.module), name, args.len());
        let adapter = self.resolve_call(&id, module.is_some(), &expr.span)?;
        let (ty, kind) = if let Some(join @ Adapter::Join { separator: false }) = adapter
            && let [
                Expr {
                    span: map_span,
                    node:
                        Node::Call {
                            module: Some(map_module),
                            name: map_name,
                            args: map_args,
                        },
                    ..
                },
            ] = args
            && map_module == "Enum"
            && map_name == "map"
            && let [source, mapper] = map_args.as_slice()
            && let Some(map @ Adapter::Iterate(Iteration::EnumMap)) =
                self.resolve_call(&FunctionId::new(map_module, map_name, 2), true, map_span)?
        {
            let source = self.expression(source, caller, params)?;
            let mapper = self.expression(mapper, caller, params)?;
            self.record_adapter(map);
            let (ty, kind) = if self.may_be_stream(source.ty) {
                self.lower_adapter(map, vec![source, mapper], map_span)?
            } else {
                self.iterate([source, mapper], Iteration::EnumMap, map_span, true)?
            };
            if ty.is_binary() {
                self.record_adapter(join);
                self.record_capability(Capability::ENUM_MAP_JOIN, "Enum.map/2 |> Enum.join/1");
                (ty, kind)
            } else {
                let items = TypedExpr {
                    id: args[0].id.clone(),
                    span: map_span.clone(),
                    ty,
                    kind,
                };
                self.lower_adapter(join, vec![items], &expr.span)?
            }
        } else {
            let args = self.collection_items(args, caller, params)?;
            let depth = self.stack.len();
            let direct = self
                .catches
                .protected
                .as_ref()
                .is_some_and(|(level, site)| *level == depth && site == &expr.id);
            let saved = self.catches.direct;
            self.catches.direct = direct.then_some(depth);
            let result = self.lower_call_site(id, adapter, args, &expr.span, true);
            self.catches.direct = saved;
            result?
        };
        Ok(self.raising_call(TypedExpr {
            id: expr.id.clone(),
            span: expr.span.clone(),
            ty,
            kind,
        }))
    }

    /// A call to a function whose body always raises raises too, as a raise
    /// in place does: nothing after it runs. The call is followed by an
    /// unreachable marker, so it diverges for its callers, and code that
    /// would use its value (a placeholder type) is never analyzed. The
    /// callee's body is known once it is lowered; a recursive call to a
    /// function still being lowered stays an ordinary call.
    fn raising_call(&self, call: TypedExpr) -> TypedExpr {
        let ExprKind::Call(instance, _) = &call.kind else {
            return call;
        };
        if !self
            .lowered
            .get(instance)
            .is_some_and(|lowered| lowered.body.diverges())
        {
            return call;
        }
        let unreachable = TypedExpr {
            id: format!("{}.unreachable", call.id),
            span: call.span.clone(),
            ty: call.ty,
            kind: ExprKind::Unreachable,
        };
        TypedExpr {
            id: format!("{}.raises", call.id),
            span: call.span.clone(),
            ty: call.ty,
            kind: ExprKind::Block(vec![call, unreachable]),
        }
    }

    fn lower_caught_stack_prefix(
        &self,
        operands: Vec<TypedExpr>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let [module, trace] = operands.as_slice() else {
            unreachable!("caught_stack_prefix has two operands");
        };
        let (ExprKind::Atom(module), ExprKind::TryStacktrace { stop_before: None }) =
            (&module.kind, &trace.kind)
        else {
            return Err(self.reject(
                "EXN-TYPE",
                "caught stack prefix requires a literal module and __STACKTRACE__",
                span,
            ));
        };
        Ok((
            trace.ty,
            ExprKind::TryStacktrace {
                stop_before: Some(module.clone()),
            },
        ))
    }

    fn try_expression(
        &mut self,
        expression: &Expr,
        caller: &FunctionId,
        params: &[(u32, Type)],
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let Node::Try {
            body,
            success,
            cleanup,
            rescues,
            catches,
            exits,
            errors,
        } = &expression.node
        else {
            unreachable!("try lowering requires a try form");
        };
        let (success, cleanup) = (success.as_deref(), cleanup.as_deref());
        let catches = [
            (TransferKind::Throw, catches.as_slice()),
            (TransferKind::Exit, exits.as_slice()),
        ];
        let span = &expression.span;
        let saved = self.catches.protected.take();
        if matches!(body.node, Node::Call { .. })
            && (!errors.is_empty()
                || !rescues.is_empty()
                || catches.iter().any(|(_, clauses)| !clauses.is_empty()))
        {
            self.catches.protected = Some((self.stack.len(), body.id.clone()));
        }
        let result = self.expression(body, caller, params);
        self.catches.protected = saved;
        let body = result?;
        let pending = matches!(&body.kind, ExprKind::Call(id, _) if !self.lowered.contains_key(id) && self.catches.provisional.contains_key(id));
        // All handlers inspect the same protected body. Traverse callees once,
        // before lowering any handler can add more specializations.
        let effects = if !errors.is_empty()
            || catches.iter().any(|(_, clauses)| !clauses.is_empty())
            || rescues.iter().any(|rescue| rescue.version.is_some())
        {
            self.catch_effects(&body)?
        } else {
            catch::Effects::default()
        };
        let mut caught = Vec::new();
        for (transfer, clauses) in catches
            .into_iter()
            .filter(|(_, clauses)| !clauses.is_empty())
        {
            let Some(reason_type) = self.caught_transfer(&effects, transfer) else {
                continue;
            };
            let id = format!("{}.caught.{}", body.id, caught.len());
            let span = body.span.clone();
            let tag = match transfer {
                TransferKind::Throw => "throw",
                TransferKind::Exit => "exit",
            };
            let (ty, kind) = self.with_caught_stack(|analyzer| {
                let subjects = catch_subjects(&mut analyzer.shapes, &id, &span, tag, reason_type);
                analyzer.match_clauses(subjects, clauses, caller, params, MatchFailure::TryCatch)
            })?;
            caught.push((
                CatchReason::Transfer(transfer),
                Box::new(TypedExpr { id, span, ty, kind }),
            ));
        }
        if !errors.is_empty() && !effects.errors_handled() {
            let mut layout = self.catch_error_layout(&effects, &body)?;
            let id = format!("{}.caught.error", body.id);
            let span = body.span.clone();
            let (ty, kind) = self.with_caught_stack(|analyzer| {
                let subjects =
                    catch_subjects(&mut analyzer.shapes, &id, &span, "error", layout.reason);
                let result = analyzer.match_clauses(
                    subjects,
                    errors,
                    caller,
                    params,
                    MatchFailure::TryCatch,
                );
                layout.forwards = analyzer.caught_bindings.forwards;
                result
            })?;
            caught.push((
                CatchReason::Error(layout),
                Box::new(TypedExpr { id, span, ty, kind }),
            ));
            self.record_capability(Capability::CATCH_ERROR, "catch :error");
        }
        let body = if rescues.is_empty() && caught.is_empty() && !pending {
            self.try_success(body, success, caller, params, span)?
        } else {
            let success = if pending || body.diverges() {
                None
            } else {
                let value = TypedExpr {
                    id: format!("{}.returned", body.id),
                    span: body.span.clone(),
                    ty: body.ty,
                    kind: ExprKind::TryValue,
                };
                Some(Box::new(
                    self.try_success(value, success, caller, params, span)?,
                ))
            };
            let inferred_classes = if rescues
                .iter()
                .take_while(|rescue| rescue.version.is_some() || rescue.classes.is_some())
                .any(|rescue| rescue.classes.is_none())
            {
                Some(self.infer_bound_rescue_classes(&effects, &body.span)?)
            } else {
                None
            };
            let mut rescue_arms = Vec::new();
            let erlang_classes = std::cell::OnceCell::new();
            for rescue in rescues {
                if let Some(classes) = rescue.classes.as_deref().or(inferred_classes.as_deref())
                    && rescue.version.is_some()
                {
                    // Lower each body with the concrete exception struct it can bind.
                    for class in classes {
                        if class == "ErlangError" {
                            for normalized in
                                erlang_classes.get_or_init(|| self.erlang_rescue_classes(&effects))
                            {
                                rescue_arms.push((
                                    rescue,
                                    Some(std::slice::from_ref(normalized)),
                                    normalized != "ErlangError",
                                ));
                            }
                        } else {
                            rescue_arms.push((rescue, Some(std::slice::from_ref(class)), false));
                        }
                    }
                } else {
                    rescue_arms.push((rescue, rescue.classes.as_deref(), false));
                }
            }
            let mut handlers: Vec<RescueHandler> = Vec::new();
            for (rescue, classes, raw_only) in rescue_arms {
                // Only lower a bound class that can reach this clause.
                if rescue.version.is_some()
                    && let Some([class]) = classes
                    && handlers.iter().any(|handler| {
                        (!handler.raw_only || raw_only)
                            && handler
                                .classes
                                .as_deref()
                                .is_none_or(|classes| classes.contains(class))
                    })
                {
                    continue;
                }
                let binding = if let Some(version) = rescue.version {
                    let raised = match classes {
                        Some([class]) if !raw_only => {
                            self.raised_struct_binding(&effects, class, &rescue.body.span)?
                        }
                        _ => None,
                    };
                    let native_binding = !raw_only && raised.is_none();
                    let (ty, source, capability, class) =
                        if let (Some((ty, message)), Some([class])) = (raised, classes) {
                            (ty, message, Capability::RESCUE_EXCEPTION_STRUCT, class)
                        } else {
                            match classes {
                                Some([class]) if class == "ErlangError" => {
                                    let (ty, message) =
                                        self.erlang_binding(&effects, &rescue.body.span)?;
                                    (ty, message, Capability::RESCUE_ERLANG_ERROR, class)
                                }
                                Some([class]) if class == "RuntimeError" => (
                                    self.exception_shape(class),
                                    RescueMessage::Raised,
                                    Capability::RESCUE_RUNTIME_ERROR,
                                    class,
                                ),
                                Some([class]) if class == "ArithmeticError" => (
                                    self.exception_shape(class),
                                    RescueMessage::Arithmetic,
                                    Capability::RESCUE_ARITHMETIC_ERROR,
                                    class,
                                ),
                                Some([class]) if class == "Enum.EmptyError" => (
                                    self.exception_shape(class),
                                    RescueMessage::EmptyEnumeration,
                                    Capability::RESCUE_EMPTY_ENUMERATION,
                                    class,
                                ),
                                Some([class]) if class == "ArgumentError" => (
                                    self.exception_shape(class),
                                    RescueMessage::Argument,
                                    Capability::RESCUE_ARGUMENT_ERROR,
                                    class,
                                ),
                                Some([class]) if class == "SystemLimitError" => (
                                    self.exception_shape(class),
                                    RescueMessage::SystemLimit,
                                    Capability::RESCUE_SYSTEM_LIMIT_ERROR,
                                    class,
                                ),
                                Some([class]) if class == "Regex.CompileError" => (
                                    self.exception_shape(class),
                                    RescueMessage::RegexCompile,
                                    Capability::RESCUE_REGEX_COMPILE_ERROR,
                                    class,
                                ),
                                Some([class]) if class == "CondClauseError" => (
                                    self.exception_fields_shape(class, []),
                                    RescueMessage::CondClause,
                                    Capability::RESCUE_COND_CLAUSE_ERROR,
                                    class,
                                ),
                                Some([class]) if class == "FunctionClauseError" => {
                                    let ty = self.function_clause_binding_shape(
                                        &effects,
                                        &rescue.body.span,
                                    )?;
                                    (
                                        ty,
                                        RescueMessage::FunctionClause {
                                            native: ty,
                                            includes_raised: false,
                                        },
                                        Capability::RESCUE_FUNCTION_CLAUSE_ERROR,
                                        class,
                                    )
                                }
                                Some([class]) if class == "Protocol.UndefinedError" => (
                                    self.enumerable_error_shape(),
                                    RescueMessage::EnumerableAtom,
                                    Capability::RESCUE_PROTOCOL_UNDEFINED_ERROR,
                                    class,
                                ),
                                Some([class]) if class == "UndefinedFunctionError" => (
                                    {
                                        let nil = self.shapes.atom("nil");
                                        let arity = self.rescue_arity(&effects, "undef");
                                        self.exception_fields_shape(
                                            class,
                                            [
                                                ("arity", arity),
                                                ("function", Type::ATOM),
                                                ("message", nil),
                                                ("module", Type::ATOM),
                                                ("reason", nil),
                                            ],
                                        )
                                    },
                                    RescueMessage::UndefinedFunction,
                                    Capability::RESCUE_UNDEFINED_FUNCTION_ERROR,
                                    class,
                                ),
                                Some([class]) if class == "BadBooleanError" => {
                                    let terms = effects
                                        .errors
                                        .iter()
                                        .filter_map(|kind| match kind {
                                            RawErrorKind::BadBoolean(ty) => Some(ty.ty()),
                                            _ => None,
                                        })
                                        .collect();
                                    let Some(term) = self.caught_union(terms) else {
                                        continue;
                                    };
                                    if !can_retain_exception_term(&self.shapes, self.target, term) {
                                        return Err(self.reject(
                                    "EXN-TYPE",
                                    "the BadBooleanError term cannot cross this rescue boundary",
                                    &rescue.body.span,
                                ));
                                    }
                                    let ty = self.exception_fields_shape(
                                        class,
                                        [("term", term), ("operator", Type::ATOM)],
                                    );
                                    (
                                        ty,
                                        RescueMessage::BadBoolean(term),
                                        Capability::RESCUE_BAD_BOOLEAN_ERROR,
                                        class,
                                    )
                                }
                                Some([class]) if class == "KeyError" => {
                                    let Some((ty, message)) =
                                        self.key_error_binding(&effects, &rescue.body.span)?
                                    else {
                                        continue;
                                    };
                                    (ty, message, MatchException::Key.binding_capability(), class)
                                }
                                Some([class])
                                    if let Some(exception) = MatchException::from_class(class) =>
                                {
                                    let terms = effects.terms(exception);
                                    let Some(term) = self.caught_union(terms) else {
                                        continue;
                                    };
                                    if !can_retain_exception_term(&self.shapes, self.target, term) {
                                        return Err(self.reject(
                                            "EXN-TYPE",
                                            format!(
                                                "the {class} term cannot cross this rescue boundary"
                                            ),
                                            &rescue.body.span,
                                        ));
                                    }
                                    let (ty, message) = if exception == MatchException::BadArity {
                                        let (function, args) = self.bad_arity_fields(term);
                                        let exception = self.exception_fields_shape(
                                            class,
                                            [("function", function), ("args", args)],
                                        );
                                        (
                                            exception,
                                            RescueMessage::BadArity {
                                                term,
                                                function,
                                                args,
                                            },
                                        )
                                    } else {
                                        (
                                            self.exception_field_shape(class, "term", term),
                                            RescueMessage::MatchException(term),
                                        )
                                    };
                                    (ty, message, exception.binding_capability(), class)
                                }
                                // ExUnit only raises a struct. If the predicate was
                                // statically truthy, there is no assertion to bind.
                                #[cfg(feature = "independent")]
                                Some([class]) if class == "ExUnit.AssertionError" => continue,
                                Some([class]) => {
                                    return Err(self.reject(
                                        "EXN-UNSUPPORTED",
                                        format!("rescue bindings do not support {class}"),
                                        &rescue.body.span,
                                    ));
                                }
                                _ => {
                                    return Err(self.reject(
                                        "EXN-UNSUPPORTED",
                                        "rescue bindings require named exception classes",
                                        &rescue.body.span,
                                    ));
                                }
                            }
                        };
                    self.record_capability(capability, &format!("{class} rescue binding"));
                    let mixed_native = native_binding
                        .then(|| effects.raised.get(class))
                        .flatten()
                        .filter(|types| !types.is_empty())
                        .map(|_| ty);
                    let ty = if mixed_native.is_some() {
                        self.record_capability(Capability::RESCUE_EXCEPTION_STRUCT, class);
                        self.shapes.union(effects.raised[class].iter().chain([ty]))
                    } else {
                        ty
                    };
                    Some(RescueBinding {
                        mixed_native,
                        version,
                        ty,
                        message: source,
                    })
                } else {
                    None
                };
                let mut scope = params.to_vec();
                scope.extend(
                    binding
                        .as_ref()
                        .map(|binding| (binding.version, binding.ty)),
                );
                handlers.push(RescueHandler {
                    raw_only,
                    classes: classes.map(<[String]>::to_vec),
                    binding,
                    body: self.with_caught_stack(|analyzer| {
                        #[cfg(feature = "independent")]
                        if matches!(classes, Some([class]) if class == "ExUnit.AssertionError") {
                            analyzer.caught_bindings.assertion = rescue.version;
                        }
                        analyzer.expression(&rescue.body, caller, &scope)
                    })?,
                });
                if classes.is_none() {
                    break;
                }
            }
            let values: Vec<_> = success
                .iter()
                .map(Box::as_ref)
                .chain(handlers.iter().map(|handler| &handler.body))
                .chain(caught.iter().map(|(_, handler)| handler.as_ref()))
                .filter(|body| !body.diverges())
                .map(|body| body.ty)
                .collect();
            let ty = if values.is_empty() {
                Type::ATOM
            } else {
                self.shapes.union(values)
            };
            if !rescues.is_empty() {
                self.record_capability(Capability::TRY_RESCUE, "try with rescue");
            }
            TypedExpr {
                id: format!("{}.rescued", body.id),
                span: body.span.clone(),
                ty,
                kind: ExprKind::TryHandle {
                    body: Box::new(body),
                    success,
                    rescues: handlers,
                    caught,
                },
            }
        };
        let Some(cleanup) = cleanup else {
            return Ok((body.ty, body.kind));
        };
        let cleanup = self.expression(cleanup, caller, params)?;
        self.record_capability(Capability::TRY_AFTER, "try with cleanup");
        Ok((
            body.ty,
            ExprKind::TryAfter {
                body: Box::new(body),
                cleanup: Box::new(cleanup),
                on_error: false,
            },
        ))
    }

    fn infer_bound_rescue_classes(
        &self,
        effects: &catch::Effects,
        span: &Span,
    ) -> Result<Vec<String>, Diagnostic> {
        effects.classes.iter().cloned().collect::<Result<Vec<_>, _>>().map_err(|()| {
            self.reject(
                "EXN-UNSUPPORTED",
                "rescue without a class list requires proven exception classes for the protected body",
                span,
            )
        })
    }

    pub(super) fn key_error_binding(
        &mut self,
        effects: &catch::Effects,
        span: &Span,
    ) -> Result<Option<(Type, RescueMessage)>, Diagnostic> {
        let update_keys = self.caught_union(effects.terms(MatchException::Key));
        let missing_pairs: CanonicalTypes = effects
            .errors
            .iter()
            .filter_map(|kind| match kind {
                RawErrorKind::Match(exception, ty) if exception.has_map_context() => Some(ty.ty()),
                _ => None,
            })
            .collect();
        if update_keys.is_none() && missing_pairs.is_empty() {
            return Ok(None);
        }
        if update_keys
            .into_iter()
            .chain(missing_pairs.iter())
            .any(|ty| !can_retain_exception_term(&self.shapes, self.target, ty))
        {
            return Err(self.reject(
                "EXN-TYPE",
                "the KeyError term cannot cross this rescue boundary",
                span,
            ));
        }
        let mut keys: Vec<_> = update_keys.into_iter().collect();
        let mut terms: Vec<_> = update_keys.map(|_| Type::ATOM).into_iter().collect();
        for pair in missing_pairs.iter() {
            let Some(Shape::Tuple(fields)) = self.shapes.get(pair) else {
                unreachable!("the lookup retains the key and original map");
            };
            keys.push(fields[0]);
            terms.push(fields[1]);
        }
        let key = self.shapes.union(keys);
        let term = self.shapes.union(terms);
        let missing_pairs = (!missing_pairs.is_empty()).then(|| self.shapes.union(missing_pairs));
        let exception = self.exception_fields_shape(
            "KeyError",
            [("key", key), ("term", term), ("message", Type::ATOM)],
        );
        Ok(Some((
            exception,
            RescueMessage::KeyError {
                key,
                term,
                update_keys,
                missing_pairs,
                native: exception,
                includes_raised: false,
            },
        )))
    }

    fn catch_error_layout(
        &mut self,
        effects: &catch::Effects,
        body: &TypedExpr,
    ) -> Result<CatchErrorLayout, Diagnostic> {
        let sources = &effects.errors;
        let mut tagged = vec![(Type::ATOM, None)];
        let mut variants = BTreeMap::new();
        for &key in sources {
            let source = key.map(TypeKey::ty);
            let (layout, tag) = match source {
                RawErrorKind::Raised(kind) => {
                    let class = match kind {
                        RaiseKind::Runtime | RaiseKind::ExplicitRuntime => "RuntimeError",
                        RaiseKind::Argument => "ArgumentError",
                    };
                    (self.exception_shape(class), None)
                }
                RawErrorKind::UnicodeConversion(mode) => {
                    (self.unicode_conversion_shape(mode), None)
                }
                RawErrorKind::EnumerableAtom => (self.enumerable_error_shape(), None),
                RawErrorKind::Library(exception) => (self.exception_shape(exception.class()), None),
                RawErrorKind::RaisedStruct(term) => (term, None),
                RawErrorKind::Match(exception, term) => {
                    if !can_retain_exception_term(&self.shapes, self.target, term) {
                        return Err(self.reject(
                            "EXN-TYPE",
                            "the error term cannot cross this catch boundary",
                            &body.span,
                        ));
                    }
                    (
                        self.match_error_payload(exception, term),
                        Some(exception.erlang_tag()),
                    )
                }
                RawErrorKind::BadBoolean(term) => {
                    if !can_retain_exception_term(&self.shapes, self.target, term) {
                        return Err(self.reject(
                            "EXN-TYPE",
                            "the error term cannot cross this catch boundary",
                            &body.span,
                        ));
                    }
                    (
                        self.shapes.tuple(vec![Type::ATOM, Type::ATOM, term]),
                        Some("badbool"),
                    )
                }
                RawErrorKind::Term(term) => {
                    if !can_retain_exception_term(&self.shapes, self.target, term) {
                        return Err(self.reject(
                            "EXN-TYPE",
                            "the error term cannot cross this catch boundary",
                            &body.span,
                        ));
                    }
                    (term, None)
                }
            };
            // Inference needs every reason, including distinct atom sets.
            // The runtime unpacks a reason by error kind and Rust layout.
            variants
                .entry(source.map(|ty| self.shapes.repr(ty)))
                .or_insert((source, layout));
            tagged.push((layout, tag));
        }
        let joined = self.shapes.union_with_tags(tagged);
        Ok(CatchErrorLayout {
            reason: self.catch_input(effects, None, joined),
            variants: variants.into_values().collect(),
            forwards: false,
        })
    }

    // Elixir converts these erlang:error/1 reasons into other exceptions
    // (ErlangError.normalize/2). A reason that is statically none of them
    // is reported as ErlangError with the inspected term.
    fn reported_as_erlang_error(&self, reason: &TypedExpr) -> bool {
        const ATOMS: [&str; 6] = [
            "badarg",
            "badarith",
            "system_limit",
            "cond_clause",
            "undef",
            "function_clause",
        ];
        const TUPLES: [(&str, usize); 11] = [
            ("badarity", 2),
            ("badfun", 2),
            ("badmatch", 2),
            ("badmap", 2),
            ("badbool", 3),
            ("badkey", 2),
            ("badkey", 3),
            ("case_clause", 2),
            ("else_clause", 2),
            ("try_clause", 2),
            ("badarg", 2),
        ];
        let atom_free = |ty: Type| {
            self.shapes.alternatives(&ty).iter().all(|&member| {
                !member.is_atom() && !matches!(self.shapes.get(member), Some(Shape::Tuple(_)))
            })
        };
        match &reason.kind {
            ExprKind::Atom(name) => !ATOMS.contains(&name.as_str()),
            ExprKind::Tuple(items) => match items.first() {
                Some(TypedExpr {
                    kind: ExprKind::Atom(tag),
                    ..
                }) => !TUPLES.contains(&(tag.as_str(), items.len())),
                Some(first) => self
                    .shapes
                    .alternatives(&first.ty)
                    .iter()
                    .all(|&member| !member.is_atom()),
                None => true,
            },
            _ => atom_free(reason.ty),
        }
    }

    fn match_error_payload(&mut self, exception: MatchException, term: Type) -> Type {
        if exception.has_map_context() {
            let Some(Shape::Tuple(fields)) = self.shapes.get(term) else {
                unreachable!("the lookup retains the key and original map");
            };
            let mut payload = vec![Type::ATOM, fields[0]];
            if matches!(
                exception,
                MatchException::MapKey | MatchException::ExplicitMapKey
            ) {
                payload.push(fields[1]);
            }
            return self.shapes.tagged_tuple(payload, exception.erlang_tag());
        }
        self.shapes
            .tagged_tuple(vec![Type::ATOM, term], exception.erlang_tag())
    }

    fn try_success(
        &mut self,
        value: TypedExpr,
        clauses: Option<&[Clause]>,
        caller: &FunctionId,
        params: &[(u32, Type)],
        span: &Span,
    ) -> Result<TypedExpr, Diagnostic> {
        let Some(clauses) = clauses.filter(|_| !value.diverges()) else {
            return Ok(value);
        };
        let id = format!("{}.else", value.id);
        let span = span.clone();
        let (ty, kind) =
            self.match_clauses(vec![value], clauses, caller, params, MatchFailure::TryElse)?;
        Ok(TypedExpr { id, span, ty, kind })
    }

    fn invoke(
        &mut self,
        expr: &Expr,
        callee: &Expr,
        args: &[Expr],
        caller: &FunctionId,
        params: &[(u32, Type)],
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let callee = self.expression(callee, caller, params)?;
        let args = self.collection_items(args, caller, params)?;
        self.invoke_values(&expr.id, &expr.span, callee, args)
    }

    fn invoke_values(
        &mut self,
        id: &str,
        span: &Span,
        callee: TypedExpr,
        args: Vec<TypedExpr>,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        if let Some(Shape::Union(members)) = self.shapes.get(callee.ty).cloned() {
            return self.invoke_variants(id, span, callee, args, members);
        }
        let callable = self.callable(callee.ty, &callee.span)?;
        let has_captures = !callable.captures.is_empty();
        let call = self.call_captured(id, span, callable, args, None)?;
        let ty = call.ty;
        let kind = if !has_captures {
            ExprKind::Block(vec![callee, call])
        } else {
            ExprKind::Case {
                module_subject: None,
                subjects: vec![callee],
                clauses: vec![CaseClause {
                    checks: Vec::new(),
                    bindings: Vec::new(),
                    guards: Vec::new(),
                    body: call,
                }],
                exhaustive: true,
                failure: MatchFailure::Case,
            }
        };
        Ok((ty, kind))
    }

    fn invoke_variants(
        &mut self,
        id: &str,
        span: &Span,
        callee: TypedExpr,
        args: Vec<TypedExpr>,
        members: Vec<Type>,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let mut clauses = Vec::with_capacity(members.len());
        for (member, ty) in members.into_iter().enumerate() {
            let arguments = args
                .iter()
                .enumerate()
                .map(|(index, argument)| TypedExpr {
                    id: format!("{id}.argument.{member}.{index}"),
                    span: argument.span.clone(),
                    ty: argument.ty,
                    kind: match argument.kind {
                        ExprKind::Integer(value) => ExprKind::Integer(value),
                        _ => ExprKind::CaseValue {
                            subject: index + 1,
                            steps: Vec::new(),
                        },
                    },
                })
                .collect();
            let body = match self.callable(ty, &callee.span) {
                Ok(callable) => self.call_captured(id, span, callable, arguments, Some(member))?,
                Err(error)
                    if matches!(
                        self.shapes.get(ty),
                        Some(
                            Shape::StreamIterate { .. }
                                | Shape::StreamUnfold { .. }
                                | Shape::StreamResource { .. }
                        )
                    ) =>
                {
                    return Err(error);
                }
                Err(_) => {
                    self.record_capability(
                        Capability::BAD_FUNCTION,
                        "call with a non-function alternative",
                    );
                    TypedExpr {
                        id: format!("{id}.badfunction.{member}"),
                        span: span.clone(),
                        ty: Type::ATOM,
                        kind: ExprKind::BadFunction(Box::new(TypedExpr {
                            id: format!("{id}.invalid-callee.{member}"),
                            span: callee.span.clone(),
                            ty,
                            kind: ExprKind::CaseValue {
                                subject: 0,
                                steps: vec![MatchStep::Variant(member)],
                            },
                        })),
                    }
                }
            };
            let receiver = TypedExpr {
                id: format!("{id}.receiver.{member}"),
                span: callee.span.clone(),
                ty: callee.ty,
                kind: ExprKind::CaseValue {
                    subject: 0,
                    steps: Vec::new(),
                },
            };
            clauses.push(CaseClause {
                checks: vec![MatchCheck::Variant {
                    value: receiver,
                    member,
                    id: member,
                }],
                bindings: Vec::new(),
                guards: Vec::new(),
                body,
            });
        }
        let subjects = std::iter::once(callee).chain(args).collect();
        self.record_capability(
            Capability::CLOSURE_DISPATCH,
            "call with several resolved function targets",
        );
        Ok(self.case_expression(subjects, clauses, false, MatchFailure::Unreachable))
    }

    fn callable(&self, ty: Type, span: &Span) -> Result<Callable, Diagnostic> {
        match self.shapes.get(ty).cloned() {
            Some(Shape::Function { id, remote, .. }) => Ok(Callable {
                target: id,
                layout: ty,
                remote,
                captures: Vec::new(),
                captures_after_arguments: false,
                literal_captures: BTreeMap::new(),
            }),
            Some(Shape::Closure {
                id,
                captures,
                captures_after_arguments,
                literal_captures,
            }) => Ok(Callable {
                target: id,
                layout: ty,
                remote: captures_after_arguments,
                captures,
                captures_after_arguments,
                literal_captures,
            }),
            _ => Err(self.reject(
                "EXN-CALL",
                "invocation requires function values for all alternatives",
                span,
            )),
        }
    }

    fn apply_values(
        &mut self,
        callee: TypedExpr,
        arguments: TypedExpr,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let functions = self.shapes.alternatives(&callee.ty).to_vec();
        let lists = self.shapes.alternatives(&arguments.ty).to_vec();
        if !self.shapes.is_list_domain(arguments.ty) {
            return Err(self.reject(
                "EXN-TYPE",
                "apply requires a proper list of arguments",
                &arguments.span,
            ));
        }

        let value = |subject, ty, steps| TypedExpr {
            id: format!("{}.apply.{subject}", arguments.id),
            span: span.clone(),
            ty,
            kind: ExprKind::CaseValue { subject, steps },
        };
        let mut clauses = Vec::new();
        for (function_index, function) in functions.iter().copied().enumerate() {
            let callable = self.callable(function, &callee.span)?;
            let arity = callable.target.arity - callable.captures.len();
            let name = self.callable_display(&callable, arity);
            let variant = (functions.len() > 1).then_some(function_index);
            for (list_index, list) in lists.iter().copied().enumerate() {
                let list_variant = (lists.len() > 1).then_some(functions.len() + list_index);
                let list_steps: Vec<_> = list_variant.into_iter().map(MatchStep::Variant).collect();
                let checks = || {
                    let mut checks = Vec::new();
                    if let Some(id) = variant {
                        checks.push(MatchCheck::Variant {
                            value: value(0, callee.ty, Vec::new()),
                            member: function_index,
                            id,
                        });
                    }
                    if let Some(id) = list_variant {
                        checks.push(MatchCheck::Variant {
                            value: value(1, arguments.ty, Vec::new()),
                            member: list_index,
                            id,
                        });
                    }
                    checks
                };
                let clause = |checks, body| CaseClause {
                    checks,
                    bindings: Vec::new(),
                    guards: Vec::new(),
                    body,
                };
                let element = self.shapes.list_element(list).expect("checked proper list");
                if arity == 0 || element.is_some() {
                    let prefix = functions.len() + lists.len();
                    let mut matched = checks();
                    matched.push(MatchCheck::ListPrefix {
                        value: value(1, list, list_steps.clone()),
                        id: prefix,
                        len: arity,
                        exact: true,
                    });
                    let inputs = (0..arity)
                        .map(|index| {
                            value(
                                1,
                                element.expect("nonempty argument list"),
                                vec![MatchStep::ListItem { prefix, index }],
                            )
                        })
                        .collect();
                    let body =
                        self.call_captured(&arguments.id, span, callable.clone(), inputs, variant)?;
                    clauses.push(clause(matched, body));
                }
                let term = self.bad_arity_term(function, list);
                let failure = TypedExpr {
                    id: format!("{}.badarity.{function_index}.{list_index}", arguments.id),
                    span: span.clone(),
                    ty: Type::ATOM,
                    kind: ExprKind::BadArity {
                        function: name.clone(),
                        arity,
                        arguments: Box::new(value(1, list, list_steps)),
                        term,
                    },
                };
                clauses.push(clause(checks(), failure));
            }
        }
        Ok(self.case_expression(
            vec![callee, arguments],
            clauses,
            false,
            MatchFailure::Unreachable,
        ))
    }

    fn bad_arity_term(&mut self, function: Type, args: Type) -> Option<Type> {
        self.shapes.function_inspection(function)?;
        Some(self.shapes.tuple(vec![function, args]))
    }

    fn bad_arity_fields(&mut self, term: Type) -> (Type, Type) {
        let mut functions = Vec::new();
        let mut arguments = Vec::new();
        for &member in self.shapes.alternatives(&term) {
            let Some(Shape::Tuple(fields)) = self.shapes.get(member) else {
                unreachable!("bad arity carries a tuple");
            };
            functions.push(fields[0]);
            arguments.push(fields[1]);
        }
        (self.shapes.union(functions), self.shapes.union(arguments))
    }

    fn callable_display(&self, callable: &Callable, arity: usize) -> String {
        if let Some(name) = self.shapes.function_inspection(callable.layout) {
            return name.to_owned();
        }
        if callable.target.name.starts_with("__exnative_fn_") {
            return "anonymous function".to_owned();
        }
        let module = if callable.target.module == "erlang" {
            ":erlang"
        } else {
            &callable.target.module
        };
        format!("&{module}.{}/{arity}", callable.target.name)
    }

    fn call_captured(
        &mut self,
        id: &str,
        span: &Span,
        callable: Callable,
        args: Vec<TypedExpr>,
        variant: Option<usize>,
    ) -> Result<TypedExpr, Diagnostic> {
        let arity = callable.target.arity - callable.captures.len();
        if args.len() != arity {
            let Some(function) = self
                .shapes
                .function_inspection(callable.layout)
                .map(str::to_owned)
            else {
                return Err(self.reject(
                    "EXN-CALL",
                    format!(
                        "function expects {arity} arguments, received {}",
                        args.len()
                    ),
                    span,
                ));
            };
            let element =
                (!args.is_empty()).then(|| self.shapes.union(args.iter().map(|arg| arg.ty)));
            let arguments = TypedExpr {
                id: format!("{id}.badarity-arguments"),
                span: span.clone(),
                ty: self.shapes.list(element),
                kind: ExprKind::List {
                    items: args,
                    tail: None,
                },
            };
            let term = self.bad_arity_term(callable.layout, arguments.ty);
            return Ok(TypedExpr {
                id: format!("{id}.badarity"),
                span: span.clone(),
                ty: Type::ATOM,
                kind: ExprKind::BadArity {
                    function,
                    arity,
                    arguments: Box::new(arguments),
                    term,
                },
            });
        }
        if callable.remote
            && let Some(module) = self.shapes.function_module(callable.layout)
            && self.receiver_conflict(module, &callable.target.name, arity)
        {
            let receiver = TypedExpr {
                id: format!("{id}.receiver"),
                span: span.clone(),
                ty: Type::ATOM,
                kind: ExprKind::Atom(module.to_owned()),
            };
            let operands = std::iter::once(receiver).chain(args).collect();
            let (ty, kind) =
                self.dispatch_external_call(operands, 1, &callable.target.name, vec![], span)?;
            return Ok(TypedExpr {
                id: id.into(),
                span: span.clone(),
                ty,
                kind,
            });
        }
        let adapter = self.resolve_call(&callable.target, callable.remote, span)?;
        let captures: Vec<_> = callable
            .captures
            .into_iter()
            .enumerate()
            .map(|(index, ty)| {
                let (ty, kind) = if let Some(atom) = callable.literal_captures.get(&index) {
                    (self.shapes.atom(atom), ExprKind::Atom(atom.clone()))
                } else {
                    let steps = variant
                        .into_iter()
                        .map(MatchStep::Variant)
                        .chain([MatchStep::Field(index)])
                        .collect();
                    (ty, ExprKind::CaseValue { subject: 0, steps })
                };
                TypedExpr {
                    id: format!("{id}.environment.{variant:?}.{index}"),
                    span: span.clone(),
                    ty,
                    kind,
                }
            })
            .collect();
        let inputs = if callable.captures_after_arguments {
            args.into_iter().chain(captures)
        } else {
            captures.into_iter().chain(args)
        }
        .collect();
        let (ty, kind) = self.lower_call(callable.target, adapter, inputs, span)?;
        Ok(TypedExpr {
            id: format!("{id}.call.{variant:?}"),
            span: span.clone(),
            ty,
            kind,
        })
    }

    fn resolve_call(
        &self,
        id: &FunctionId,
        remote: bool,
        span: &Span,
    ) -> Result<Option<Adapter>, Diagnostic> {
        if runtime_code::needs_runtime_code(id) {
            return Err(self.reject(
                "EXN-RUNTIME-CODE",
                format!("{id} requires runtime code evaluation or loading"),
                span,
            ));
        }
        let definition = self.definitions.get(id);
        // A native program reports the outermost call into a process
        // service, such as GenServer.call/3, rather than the spawn or
        // receive inside its captured definition. Other process operations
        // defer to a definition, which may run natively, as
        // Process.sleep/1 does.
        if self.target == Target::Native
            && (is_process_service(id) || (definition.is_none() && is_actor_operation(id)))
        {
            return Err(self.actor_error(&id.to_string(), span));
        }
        let adapter = if definition.is_none_or(|definition| definition.adapter_fallback) {
            Adapter::from_call(id)
        } else {
            None
        };
        // An adapter that needs the actor runtime can never emit native
        // Rust, even when a definition led to it: ExNative's own Process
        // defines whereis/1, so the check above lets it through.
        if self.target == Target::Native && adapter.is_some_and(Adapter::requires_actor_runtime) {
            return Err(self.actor_error(&id.to_string(), span));
        }
        if let Some(function) = definition {
            if remote && !function.public {
                return Err(self.reject("EXN-CALL", format!("{id} is private"), span));
            }
        } else if adapter.is_none() {
            return Err(if is_actor_operation(id) {
                self.actor_error(&id.to_string(), span)
            } else {
                self.reject(
                    "EXN-CALL",
                    format!("no native definition or adapter for {id}"),
                    span,
                )
            });
        }
        Ok(adapter)
    }

    fn lower_call(
        &mut self,
        id: FunctionId,
        adapter: Option<Adapter>,
        args: Vec<TypedExpr>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        self.lower_call_site(id, adapter, args, span, false)
    }

    fn lower_call_site(
        &mut self,
        id: FunctionId,
        adapter: Option<Adapter>,
        args: Vec<TypedExpr>,
        span: &Span,
        direct: bool,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let args = match self.unless_raises(args) {
            Ok(args) => args,
            Err(statements) => return Ok(Self::raising(statements)),
        };
        if let Some(operation) = self.forwarded_directory_operation(&id) {
            if let Some((provider, key)) = self.shapes.via_layout(args[0].ty) {
                return self.lower_directory_call(operation, provider, key, args, span);
            }
            let layouts = self.shapes.alternatives(&args[0].ty);
            if layouts.len() > 1
                && layouts
                    .iter()
                    .any(|&ty| self.shapes.via_layout(ty).is_some())
            {
                return self.dispatch_addresses(0, args, |analyzer, inputs| {
                    analyzer.lower_call(id.clone(), adapter, inputs, span)
                });
            }
        }
        if id.module == "ExNative.Native.ServerDirectory"
            && self
                .definitions
                .get(&id)
                .is_some_and(|function| function.native_helper)
            && let Some(directory) = args.first()
            && self.literal_module(directory).is_none()
            && self.shapes.exact_atoms(directory.ty).is_some()
        {
            return self.select_server_module(
                directory.ty,
                gen_server::Selector::Module(0),
                args,
                |analyzer, name, mut inputs| {
                    inputs[0].ty = analyzer.shapes.atom(&name);
                    inputs[0].kind = ExprKind::Atom(name);
                    analyzer.lower_call(id.clone(), adapter, inputs, span)
                },
            );
        }
        if id.module == "ExNative.Native.ServerDirectory"
            && id.name == "cast"
            && let [_, _, payload] = args.as_slice()
            && self
                .definitions
                .get(&id)
                .is_some_and(|function| function.native_helper)
        {
            self.observe_directory_cast(payload);
        }
        if id.module == "File"
            && matches!(id.name.as_str(), "open" | "open!")
            && matches!(id.arity, 1..=3)
            && self
                .definitions
                .get(&id)
                .is_some_and(|definition| definition.native_helper)
        {
            let bang = id.name == "open!";
            self.record_adapter(Adapter::PublicFileOpen {
                arity: id.arity,
                bang,
            });
            return self.lower_public_file_open(bang, args, span);
        }
        // Standard devices still use the independent read definitions.
        // The descriptor representation is only available after typing the caller.
        if id.module == "file"
            && let Some(operation) = match (id.name.as_str(), id.arity) {
                ("read", 2) => Some(FileHandleOp::Read),
                ("read_line", 1) => Some(FileHandleOp::ReadLine),
                _ => None,
            }
            && self
                .shapes
                .alternatives(&args[0].ty)
                .iter()
                .any(|&variant| self.is_raw_file(variant))
        {
            self.record_adapter(Adapter::FileHandle(operation));
            return self.lower_file_handle(operation, args);
        }
        // A process snapshot, for example, may also be nil. Let the
        // library guard select the list branch or raise FunctionClauseError.
        let adapter = if matches!(adapter, Some(Adapter::KeywordGet { .. }))
            && self.definitions.contains_key(&id)
            && !self.shapes.is_list_domain(args[0].ty)
            && self
                .shapes
                .alternatives(&args[0].ty)
                .iter()
                .any(|&ty| self.shapes.is_list_domain(ty))
        {
            None
        } else {
            adapter
        };
        Ok(match adapter {
            Some(adapter) => {
                let (ty, kind) = self.lower_adapter(adapter, args, span)?;
                self.retain_builtin_arguments(&kind);
                (ty, kind)
            }
            None => {
                let mut args = args;
                if self.target == Target::Native {
                    self.refine_call_tuple_arguments(&id, &mut args);
                }
                let (instance, ty) = if direct {
                    self.visit_body(&id, &args, span)?
                } else {
                    self.visit(&id, &args, span)?
                };
                if id.module == "proplists"
                    && id.name == "to_map"
                    && args.len() == 1
                    && self.definitions.get(&id).is_some_and(|f| f.native_helper)
                    && let Some(result) = self.property_map_result(args[0].ty, ty)
                    && result.canonical_key() != ty.canonical_key()
                {
                    // The shared callee keeps its declared return type.
                    // Only this use knows the caller's finite property keys.
                    let call = TypedExpr {
                        id: format!("{}.to_map", args[0].id),
                        span: span.clone(),
                        ty,
                        kind: ExprKind::Call(instance, args),
                    };
                    return Ok((result, ExprKind::Block(vec![call])));
                }
                (ty, ExprKind::Call(instance, args))
            }
        })
    }

    fn exception_shape(&mut self, class: &str) -> Type {
        self.exception_field_shape(class, "message", Type::Binary)
    }

    fn exception_field_shape(&mut self, class: &str, field: &str, ty: Type) -> Type {
        self.exception_fields_shape(class, [(field, ty)])
    }

    fn exception_fields_shape<const N: usize>(
        &mut self,
        class: &str,
        fields: [(&str, Type); N],
    ) -> Type {
        let module = format!("Elixir.{class}");
        self.shapes.register_struct_inspection(
            &module,
            StructInspection {
                name: class.to_owned(),
                labels: fields
                    .iter()
                    .map(|(field, _)| ((*field).to_owned(), format!("{field}:")))
                    .collect(),
                derived: None,
            },
        );
        let mut fields: Vec<_> = [("__exception__", Type::ATOM)]
            .into_iter()
            .chain(fields)
            .map(|(field, ty)| (field.to_owned(), ty))
            .collect();
        let order: Vec<_> = fields.iter().map(|(field, _)| field.clone()).collect();
        fields.sort_by(|(left, _), (right, _)| left.cmp(right));
        self.shapes.struct_type(module, fields, &order)
    }

    fn message_exception(
        &mut self,
        kind: RaiseKind,
        options: TypedExpr,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let (class, default) = match kind {
            RaiseKind::Runtime | RaiseKind::ExplicitRuntime => ("RuntimeError", "runtime error"),
            RaiseKind::Argument => ("ArgumentError", "argument error"),
        };
        let unsupported = || {
            self.reject(
                "EXN-CALL",
                format!("native {class}.exception/1 expects a binary, [], or a literal message keyword list"),
                &options.span,
            )
        };
        let message = if options.ty.is_binary() {
            options
        } else {
            let ExprKind::List { items, tail: None } = options.kind else {
                return Err(unsupported());
            };
            if items.is_empty() {
                TypedExpr {
                    id: format!("{}.default_message", options.id),
                    span: options.span.clone(),
                    ty: Type::Binary,
                    kind: ExprKind::Binary(default.as_bytes().to_vec()),
                }
            } else {
                let Ok([entry]): Result<[_; 1], _> = items.try_into() else {
                    return Err(unsupported());
                };
                let ExprKind::Tuple(fields) = entry.kind else {
                    return Err(unsupported());
                };
                let Ok([key, value]): Result<[_; 2], _> = fields.try_into() else {
                    return Err(unsupported());
                };
                if !matches!(&key.kind, ExprKind::Atom(name) if name == "message")
                    || !value.ty.is_binary()
                {
                    return Err(unsupported());
                }
                value
            }
        };
        let marker = TypedExpr {
            id: format!("{}.exception_marker", message.id),
            span: message.span.clone(),
            ty: self.shapes.atom("true"),
            kind: ExprKind::Atom("true".into()),
        };
        Ok((
            self.exception_shape(class),
            ExprKind::Struct(vec![(0, marker), (1, message)]),
        ))
    }

    fn record_adapter(&mut self, adapter: Adapter) {
        let path = self.path(adapter.name());
        self.reachability
            .adapters
            .entry(adapter.name().to_owned())
            .or_insert(path);
        self.record_capability(adapter.capability(), adapter.name());
    }

    fn lower_adapter(
        &mut self,
        adapter: Adapter,
        args: Vec<TypedExpr>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        if let Some(name) = stream::consumer(adapter)
            && let Some(source) = args.first()
        {
            if self.may_be_stream(source.ty) {
                let consumer = FunctionId::new("ExNative.Native.EnumFinite", name, args.len());
                return self.lower_call(consumer, None, args, span);
            }
            self.reject_own_enumerable(adapter, source)?;
        }
        // erlang:element/2 is Kernel.elem/2 with the position first and
        // counting from one; the element lowering reports errors in those
        // terms already.
        if adapter == Adapter::ErlangElement {
            let mut args = args.into_iter();
            let position = args.next().expect("resolved element position");
            let tuple = args.next().expect("resolved element tuple");
            if !position.ty.is_integer() {
                return Err(self.reject(
                    "EXN-TYPE",
                    "erlang.element/2 requires an integer position",
                    &position.span,
                ));
            }
            let index = if let ExprKind::Integer(value) = position.kind
                && let Some(index) = value.checked_sub(1)
            {
                TypedExpr {
                    kind: ExprKind::Integer(index),
                    ..position
                }
            } else {
                let one = TypedExpr {
                    id: format!("{}.one", position.id),
                    span: position.span.clone(),
                    ty: Type::Integer,
                    kind: ExprKind::Integer(1),
                };
                let id = format!("{}.index", position.id);
                let at = position.span.clone();
                let (ty, kind) = self.lower_adapter(
                    Adapter::IntegerBinary(BinaryOp::Subtract),
                    vec![position, one],
                    &at,
                )?;
                TypedExpr {
                    id,
                    span: at,
                    ty,
                    kind,
                }
            };
            return self.lower_adapter(Adapter::TupleElement, vec![tuple, index], span);
        }
        if let Some(operands) = self.partial_arithmetic_operands(adapter, &args) {
            return self.lower_partial_arithmetic(adapter, args, &operands, span);
        }
        let adapter = match adapter {
            Adapter::Tcp(TcpAdapter {
                operation: TcpOperation::Port,
                ..
            }) if matches!(self.shapes.get(args[0].ty), Some(Shape::UdpSocket)) => {
                Adapter::Udp(UdpAdapter {
                    operation: UdpOperation::Port,
                    name: "inet.port/1",
                })
            }
            adapter => adapter.specialize(&args),
        };
        self.record_adapter(adapter);
        let mut args = args.into_iter();
        let kind = match adapter {
            Adapter::Tcp(adapter) => return self.lower_tcp(adapter, args.collect(), span),
            Adapter::Udp(adapter) => return self.lower_udp(adapter, args.collect(), span),
            Adapter::Inet(adapter) => return self.lower_inet(adapter, args.collect(), span),
            Adapter::InetText(adapter) => {
                return Ok(self.lower_inet_text(adapter, args.collect()));
            }
            Adapter::InetFormatError => {
                let helper = FunctionId::new("ExNative.Native.InetError", "format_error", 1);
                return self.lower_call(helper, None, args.collect(), span);
            }
            Adapter::HostName => return Ok(self.host_name()),
            Adapter::SendFile(name) => return self.send_file(name, args.collect(), span),
            Adapter::SendFileTo(source) => {
                return self.lower_send_file(source, args.collect(), span);
            }
            Adapter::DecodePacket => return self.lower_decode_packet(args.collect()),
            Adapter::SocketOptions(adapter) => {
                return self.lower_socket_options(adapter, args.collect(), span);
            }
            Adapter::Enumerable(callback) => {
                return self.lower_enumerable(callback, args.collect(), span);
            }
            Adapter::BifKeysortFirst => return self.sort_first_integer_key(args.collect(), span),
            Adapter::BifMapUpdate => return self.map_update_same_layout(args.collect(), span),
            Adapter::BifMapPathUpdate => return self.map_path_update(args.collect(), span),
            Adapter::EnumerableFunctionReduce => {
                return self.lower_enumerable_function(args.collect(), span);
            }
            Adapter::BifOnError => return self.cleanup_on_error(args.collect(), span),
            Adapter::CollectableInto => {
                let seed = args.next().expect("resolved Collectable destination");
                return self.collectable_into(seed, span).map(|(_, call)| call);
            }
            Adapter::BifCollectableOpen => {
                let seed = args.next().expect("resolved Collectable destination");
                return self.collectable_open(seed, span);
            }
            Adapter::BifCollectablePrepend => {
                let item = args.next().expect("resolved Collectable item");
                let tail = args.next().expect("resolved Collectable accumulator");
                return self.collectable_prepend(item, tail);
            }
            Adapter::Math(MathFunction::Constant { bits, .. }) => {
                (Type::Float, ExprKind::Float(bits))
            }
            Adapter::Math(MathFunction::Computed { call, .. }) => {
                (Type::Float, ExprKind::Math(call, args.collect()))
            }
            Adapter::FileHandle(operation) => {
                return self.lower_file_handle(operation, args.collect());
            }
            Adapter::PublicFileOpen { bang, .. } => {
                return self.lower_public_file_open(bang, args.collect(), span);
            }
            Adapter::StandardFileWrite => {
                return self.lower_file_handle(FileHandleOp::Write, args.collect());
            }
            Adapter::StdioIsTerminal => {
                let stream = args.next().expect("standard I/O stream");
                let fd = match &stream.kind {
                    ExprKind::Atom(name) if name == "stdin" => "stdin",
                    ExprKind::Atom(name) if name == "stdout" => "stdout",
                    ExprKind::Atom(name) if name == "stderr" => "stderr",
                    _ => {
                        return Err(self.reject(
                            "EXN-TYPE",
                            "standard I/O terminal detection requires a literal :stdin, :stdout, or :stderr",
                            &stream.span,
                        ));
                    }
                };
                (Type::ATOM, ExprKind::StdioIsTerminal(fd))
            }
            Adapter::StandardInput { count, latin1 } => {
                let prompt = args.next().expect("standard input prompt");
                let count = count.then(|| args.next().expect("standard input count"));
                if !prompt.ty.is_binary()
                    || count.as_ref().is_some_and(|count| !count.ty.is_integer())
                {
                    return Err(self.reject(
                        "EXN-TYPE",
                        "standard input requires a binary prompt and integer character count",
                        span,
                    ));
                }
                let error = self
                    .shapes
                    .tagged_tuple(vec![Type::ATOM, Type::ATOM], "error");
                let translation_error = latin1.then(|| {
                    let reason = self
                        .shapes
                        .tagged_tuple(vec![Type::ATOM, Type::ATOM, Type::ATOM], "no_translation");
                    self.shapes.tagged_tuple(vec![Type::ATOM, reason], "error")
                });
                (
                    self.shapes.union(
                        [Type::ATOM, Type::Binary, error]
                            .into_iter()
                            .chain(translation_error),
                    ),
                    ExprKind::StandardInput {
                        prompt: Box::new(prompt),
                        count: count.map(Box::new),
                        error,
                        translation_error,
                        asynchronous: self.target == Target::Actor,
                    },
                )
            }
            Adapter::Puts { device } | Adapter::WriteChars { device, .. } => {
                let newline = matches!(adapter, Adapter::Puts { .. });
                let raw = matches!(
                    adapter,
                    Adapter::WriteChars {
                        string_chars: false,
                        ..
                    }
                );
                let channel = if device {
                    match &args.as_slice()[0].kind {
                        ExprKind::Atom(name) if !raw && name == "stdio" => {
                            Some(OutputChannel::Stdout)
                        }
                        ExprKind::Atom(name) if !raw && name == "stderr" => {
                            Some(OutputChannel::Stderr)
                        }
                        ExprKind::Atom(name) if !newline && name == "standard_io" => {
                            Some(OutputChannel::Stdout)
                        }
                        ExprKind::Atom(name) if !newline && name == "standard_error" => {
                            Some(OutputChannel::Stderr)
                        }
                        _ => None,
                    }
                } else {
                    Some(OutputChannel::Stdout)
                };
                if newline && (self.target == Target::Actor || channel.is_none()) {
                    let helper = FunctionId::new(
                        "ExNative.Native.BinaryDevice",
                        "puts",
                        usize::from(device) + 1,
                    );
                    return self.lower_call(helper, None, args.collect(), span);
                }
                if let Adapter::WriteChars {
                    string_chars,
                    host: false,
                    ..
                } = adapter
                    && (self.target == Target::Actor || channel.is_none())
                {
                    let (module, name) = if string_chars {
                        ("ExNative.Native.BinaryDevice", "write")
                    } else {
                        ("ExNative.Native.IoOutput", "put_chars")
                    };
                    let helper = FunctionId::new(module, name, usize::from(device) + 1);
                    return self.lower_call(helper, None, args.collect(), span);
                }
                let channel = channel.ok_or_else(|| {
                    let message = format!(
                        "{} requires a literal standard output or error device",
                        adapter.name()
                    );
                    self.reject("EXN-UNSUPPORTED", message, &args.as_slice()[0].span)
                })?;
                if device {
                    args.next().expect("resolved output device");
                    self.record_capability(channel.capability(), adapter.name());
                }
                let argument = args.next().expect("resolved output arity");
                let argument = if self.shapes.is_list_domain(argument.ty) {
                    self.chardata_value(argument, ChardataMode::Io)?
                } else {
                    argument
                };
                if raw && !argument.ty.is_binary() {
                    if self
                        .shapes
                        .alternatives(&argument.ty)
                        .iter()
                        .any(|ty| ty.is_binary())
                    {
                        return Err(self.reject(
                            "EXN-TYPE",
                            "native io:put_chars requires typed chardata",
                            &argument.span,
                        ));
                    }
                    self.record_capability(Capability::RAISE, adapter.name());
                    let error = TypedExpr {
                        id: format!("{}.badarg", argument.id),
                        span: argument.span.clone(),
                        ty: Type::ATOM,
                        kind: ExprKind::BifArgumentError {
                            details: BifArgumentDetails::Literal(String::new()),
                            origin: None,
                        },
                    };
                    return Ok((Type::ATOM, ExprKind::Block(vec![argument, error])));
                }
                if !self.shapes.alternatives(&argument.ty).iter().all(|ty| {
                    matches!(
                        ty,
                        Type::Binary | Type::Atom(_) | Type::Integer | Type::Float
                    )
                }) {
                    return Err(self.reject(
                        "EXN-TYPE",
                        format!(
                            "{} requires a binary, chardata list, atom, integer, or float",
                            adapter.name()
                        ),
                        span,
                    ));
                }
                if self
                    .shapes
                    .alternatives(&argument.ty)
                    .iter()
                    .any(|ty| ty.is_float())
                {
                    self.record_capability(Capability::FLOAT_FORMATTING, adapter.name());
                }
                (
                    Type::ATOM,
                    ExprKind::Puts(Box::new(argument), channel, newline),
                )
            }
            Adapter::IoInspect { .. } | Adapter::IoInspectDevice => {
                let device = (adapter == Adapter::IoInspectDevice)
                    .then(|| args.next().expect("resolved IO.inspect device"));
                let value = args.next().expect("resolved IO.inspect arity");
                return self.inspect_to_output(device, value, args.next().as_ref(), adapter.name());
            }
            Adapter::Inspect { .. } => {
                let value = args.next().expect("resolved inspect arity");
                return self.inspect_value(value, args.next().as_ref());
            }
            Adapter::InspectConcat => {
                let left = args.next().expect("resolved concat arity");
                let right = args.next().expect("resolved concat arity");
                return self.inspection_concat(left, right);
            }
            Adapter::InspectBreak { .. } => {
                let separator = args.next().unwrap_or_else(|| TypedExpr {
                    id: "inspect-break-separator".into(),
                    span: span.clone(),
                    ty: Type::Binary,
                    kind: ExprKind::Binary(b" ".to_vec()),
                });
                return self.inspection_break(separator);
            }
            Adapter::InspectGroup => {
                return self.inspection_group(args.next().expect("resolved group arity"));
            }
            Adapter::InspectNest { .. } => {
                let document = args.next().expect("resolved nest arity");
                let level = args.next().expect("resolved nest arity");
                return self.inspection_nest(document, level, args.next().as_ref());
            }
            Adapter::ExceptionMessage => {
                let value = args.next().expect("resolved Exception.message arity");
                return self.exception_message_adapter(value, span, adapter.name());
            }
            Adapter::AtomToCharlist => {
                let value = args.next().expect("resolved atom_to_list arity");
                // The charlist conversion is the runtime's UTF-8 decoder.
                self.record_capability(Capability::UTF8_CHARDATA, adapter.name());
                let can_fail = !value.ty.is_atom();
                if can_fail {
                    self.record_capability(Capability::ATOM_TO_BINARY_TYPE_CHECK, adapter.name());
                }
                let actor_arguments =
                    (can_fail && self.retains_arguments() && self.shapes.is_sendable(value.ty))
                        .then(|| self.shapes.list(Some(value.ty)));
                // The charlist of the name's UTF-8 is atom_to_list's, and
                // both word a wrong argument alike.
                let name = TypedExpr {
                    id: format!("{}.name", value.id),
                    span: span.clone(),
                    ty: Type::Binary,
                    kind: ExprKind::AtomToBinary {
                        function: "atom_to_list",
                        value: Box::new(value),
                        actor_arguments,
                    },
                };
                (
                    self.shapes.list(Some(Type::Integer)),
                    ExprKind::StringToCharlist(Box::new(name)),
                )
            }
            Adapter::AtomToBinary => {
                let value = args.next().expect("resolved Atom.to_string arity");
                let can_fail = !value.ty.is_atom();
                if can_fail {
                    self.record_capability(Capability::ATOM_TO_BINARY_TYPE_CHECK, adapter.name());
                }
                let actor_arguments =
                    (can_fail && self.retains_arguments() && self.shapes.is_sendable(value.ty))
                        .then(|| self.shapes.list(Some(value.ty)));
                (
                    Type::Binary,
                    ExprKind::AtomToBinary {
                        function: "atom_to_binary",
                        value: Box::new(value),
                        actor_arguments,
                    },
                )
            }
            Adapter::StringToCharlist => {
                let value = args.next().expect("resolved String.to_charlist arity");
                if !value.ty.is_binary() {
                    return Err(self.reject(
                        "EXN-TYPE",
                        "String.to_charlist/1 requires a binary",
                        &value.span,
                    ));
                }
                let helper = FunctionId::new("ExNative.Native.StringCharlist", "convert", 1);
                return self.lower_call(helper, None, vec![value], span);
            }
            Adapter::OsGetenv(_) => {
                let name = args.next().expect("resolved os.getenv/1 arity");
                let default = args.next();
                let charlist = self.shapes.list(Some(Type::Integer));
                if !self.shapes.same_repr(name.ty, charlist) {
                    return Err(self.reject(
                        "EXN-TYPE",
                        "os.getenv/1 requires a flat list of integers",
                        &name.span,
                    ));
                }
                (
                    self.shapes.union([
                        default.as_ref().map_or(Type::ATOM, |value| value.ty),
                        charlist,
                    ]),
                    ExprKind::OsGetenv {
                        name: Box::new(name),
                        default: default.map(Box::new),
                        value: charlist,
                    },
                )
            }
            Adapter::OsFindExecutable(_) => {
                let name = args.next().expect("resolved executable name");
                let path = args.next();
                for argument in std::iter::once(&name).chain(path.as_ref()) {
                    if !self
                        .shapes
                        .alternatives(&argument.ty)
                        .iter()
                        .all(|&member| {
                            matches!(
                                self.shapes.list_element(member),
                                Some(None | Some(Type::Integer))
                            )
                        })
                    {
                        return Err(self.reject(
                            "EXN-TYPE",
                            "native executable lookup requires flat lists of integers",
                            &argument.span,
                        ));
                    }
                }
                self.record_capability(Capability::FILENAME, adapter.name());
                self.record_capability(Capability::OS_ENVIRONMENT, adapter.name());
                self.record_capability(Capability::TYPED_LIST, adapter.name());
                let characters = self.shapes.list(Some(Type::Integer));
                (
                    self.shapes.union([Type::ATOM, characters]),
                    ExprKind::FindExecutable {
                        name: Box::new(name),
                        path: path.map(Box::new),
                        characters,
                    },
                )
            }
            Adapter::SystemFindExecutable => {
                let helper = FunctionId::new("ExNative.Native.System", "find_executable", 1);
                return self.lower_call(helper, None, args.collect(), span);
            }
            Adapter::WorkingDirectory(binary) => self.working_directory(binary, adapter.name()),
            Adapter::FileErrorFunction(label) => {
                let (module, function) = label.split_once('.').expect("file adapter module");
                let (function, _) = function.split_once('/').expect("file adapter arity");
                let helper = if module == "file" {
                    "ExNative.Native.FileError"
                } else {
                    "ExNative.Native.File"
                };
                let helper = FunctionId::new(helper, function, args.len());
                return self.lower_call(helper, None, args.collect(), span);
            }
            Adapter::HomeDirectory(query) => self.home_directory(query, args.next())?,
            Adapter::FilesystemMutation(operation) => self.filesystem_mutation(
                operation,
                args.next().expect("resolved file mutation arity"),
            )?,
            Adapter::WriteFile(arity) => {
                let helper = FunctionId::new("ExNative.Native.FileWrite", "write", arity);
                return self.lower_call(helper, None, args.collect(), span);
            }
            Adapter::WriteBinaryFile => self.write_binary_file(args)?,
            Adapter::CopyFile(_) => self.copy_file(
                args.next().expect("resolved file copy source"),
                args.next().expect("resolved file copy destination"),
                args.next(),
            )?,
            Adapter::FileTypeInfo { follow, .. } => self.file_type_info(
                follow,
                args.next().expect("resolved file type arity"),
                args.next(),
            )?,
            Adapter::FileInfo => {
                let operands =
                    std::array::from_fn(|_| args.next().expect("resolved file info arity"));
                self.file_info(operands)?
            }
            Adapter::FileInfoFunction(label) => {
                let (_, signature) = label.rsplit_once('.').expect("file info adapter module");
                let (function, _) = signature.split_once('/').expect("file info adapter arity");
                let helper = FunctionId::new("ExNative.Native.FileInfo", function, args.len());
                return self.lower_call(helper, None, args.collect(), span);
            }
            Adapter::ReadFileLink => {
                self.read_link(args.next().expect("resolved read link arity"))?
            }
            Adapter::WildcardFiles => self.wildcard_files(
                args.next().expect("resolved wildcard"),
                args.next().expect("resolved wildcard directory"),
            ),
            Adapter::SafeRelativePath => {
                self.record_capability(Capability::TYPED_LIST, adapter.name());
                let paths = Box::new([
                    args.next().expect("resolved relative path argument"),
                    args.next().expect("resolved relative path root"),
                ]);
                let charlist = self.shapes.list(Some(Type::Integer));
                (
                    self.shapes.union([Type::ATOM, Type::Binary, charlist]),
                    ExprKind::SafeRelativePath { paths, charlist },
                )
            }
            Adapter::FilesystemPairOperation(operation) => {
                let mut args = args;
                let paths =
                    std::array::from_fn(|_| args.next().expect("resolved create link arity"));
                self.filesystem_pair_operation(operation, paths)?
            }
            Adapter::IoChardataToString => {
                let helper = FunctionId::new("ExNative.Native.IO", "chardata_to_string", 1);
                return self.lower_call(helper, None, args.collect(), span);
            }
            Adapter::ListDirectory { public, .. } => {
                if public {
                    let helper = FunctionId::new("ExNative.Native.File", "ls", args.len());
                    return self.lower_call(helper, None, args.collect(), span);
                }
                let path = args.next().expect("resolved file list directory arity");
                if !path.ty.is_binary() {
                    return Err(self.reject(
                        "EXN-TYPE",
                        "native file:list_dir requires a binary path",
                        &path.span,
                    ));
                }
                self.record_capability(Capability::TYPED_LIST, adapter.name());
                let characters = self.shapes.list(Some(Type::Integer));
                let names = self.shapes.list(Some(characters));
                let ok = self.shapes.tagged_tuple(vec![Type::ATOM, names], "ok");
                let error = self
                    .shapes
                    .tagged_tuple(vec![Type::ATOM, Type::ATOM], "error");
                (
                    self.shapes.union([ok, error]),
                    ExprKind::ListDirectory {
                        path: Box::new(path),
                        ok,
                        error,
                    },
                )
            }
            Adapter::ReadFile { public, .. } => {
                if public {
                    let helper = FunctionId::new("ExNative.Native.File", "read", args.len());
                    return self.lower_call(helper, None, args.collect(), span);
                }
                let path = args.next().expect("resolved file read arity");
                if !path.ty.is_binary() {
                    return Err(self.reject(
                        "EXN-TYPE",
                        "native file:read_file requires a binary path",
                        &path.span,
                    ));
                }
                let options = args.next();
                if let Some(options) = &options
                    && !self.shapes.alternatives(&options.ty).iter().all(|&member| {
                        matches!(
                            self.shapes.list_element(member),
                            Some(None | Some(Type::Atom(_)))
                        )
                    })
                {
                    return Err(self.reject(
                        "EXN-TYPE",
                        "native file read options require a proper list of atoms",
                        &options.span,
                    ));
                }
                let ok = self
                    .shapes
                    .tagged_tuple(vec![Type::ATOM, Type::Binary], "ok");
                let error = self
                    .shapes
                    .tagged_tuple(vec![Type::ATOM, Type::ATOM], "error");
                (
                    self.shapes.union([ok, error]),
                    ExprKind::ReadFile {
                        path: Box::new(path),
                        options: options.map(Box::new),
                        ok,
                        error,
                    },
                )
            }
            Adapter::OsEnvironmentList(pairs) => {
                self.record_capability(Capability::OS_ENVIRONMENT, adapter.name());
                self.record_capability(Capability::TYPED_LIST, adapter.name());
                let characters = self.shapes.list(Some(Type::Integer));
                let entry = if pairs {
                    self.shapes.tuple(vec![characters, characters])
                } else {
                    characters
                };
                (
                    self.shapes.list(Some(entry)),
                    ExprKind::OsEnvironmentList(pairs),
                )
            }
            Adapter::SystemEnvironmentList => {
                let helper = FunctionId::new("ExNative.Native.System", "get_env", 0);
                return self.lower_call(helper, None, args.collect(), span);
            }
            Adapter::SystemEnv(op) => {
                let name = args.next().expect("resolved System environment name");
                if !name.ty.is_binary() {
                    return Err(self.reject(
                        "EXN-TYPE",
                        format!("{} requires a binary variable name", adapter.name()),
                        &name.span,
                    ));
                }
                let default = args.next();
                if let Some(default) = &default
                    && !default.ty.is_binary()
                    && !matches!(&default.kind, ExprKind::Atom(atom) if atom == "nil")
                {
                    return Err(self.reject(
                        "EXN-TYPE",
                        "System.get_env/2 requires a binary or nil default",
                        &default.span,
                    ));
                }
                // String.to_charlist/1 of the name reports invalid UTF-8.
                self.record_capability(Capability::UTF8_CHARDATA, adapter.name());
                let found = match op {
                    SystemEnvOp::Fetch => self.shapes.tuple(vec![Type::ATOM, Type::Binary]),
                    SystemEnvOp::Get | SystemEnvOp::GetDefault => Type::Binary,
                };
                let missing = default.as_ref().map_or(Type::ATOM, |default| default.ty);
                (
                    self.shapes.union([found, missing]),
                    ExprKind::SystemEnv {
                        op,
                        name: Box::new(name),
                        default: default.map(Box::new),
                        found,
                    },
                )
            }
            Adapter::PosixCalendar(operation) => {
                let value = args.next().expect("resolved calendar time input");
                let ty = match operation {
                    PosixCalendar::ToUtc | PosixCalendar::ToLocal => {
                        let triple = self.shapes.tuple(vec![Type::Integer; 3]);
                        self.shapes.tuple(vec![triple, triple])
                    }
                    PosixCalendar::FromUtc => Type::Integer,
                };
                (ty, ExprKind::PosixCalendar(operation, Box::new(value)))
            }
            Adapter::CalendarUnixFunction(label) => {
                let (_, signature) = label.rsplit_once('.').expect("calendar adapter module");
                let (function, _) = signature.split_once('/').expect("calendar adapter arity");
                let helper = FunctionId::new("ExNative.Native.CalendarUnix", function, args.len());
                return self.lower_call(helper, None, args.collect(), span);
            }
            Adapter::UnicodeTitlecase => {
                let value = args.next().expect("resolved Unicode titlecase input");
                if let Some(item) = self.shapes.list_element(value.ty) {
                    if item.is_none() {
                        return Ok((value.ty, value.kind));
                    }
                    if item.is_some_and(Type::is_integer) {
                        self.record_capability(Capability::TYPED_LIST, adapter.name());
                        self.record_capability(Capability::LIST_TITLECASE, adapter.name());
                        return Ok((value.ty, ExprKind::UnicodeListTitlecase(Box::new(value))));
                    }
                }
                if !value.ty.is_binary() {
                    return Err(self.reject(
                        "EXN-TYPE",
                        "native string:titlecase requires a binary or a typed charlist",
                        &value.span,
                    ));
                }
                self.record_capability(Capability::BINARY_TITLECASE, adapter.name());
                let error = self
                    .shapes
                    .tagged_tuple(vec![Type::ATOM, Type::Binary], "badarg");
                (
                    Type::Binary,
                    ExprKind::UnicodeTitlecase {
                        value: Box::new(value),
                        error,
                    },
                )
            }
            Adapter::JaroSimilarity { public } => {
                let left = args.next().expect("left Jaro argument");
                let right = args.next().expect("right Jaro argument");
                for argument in [&left, &right] {
                    if !argument.ty.is_binary() {
                        return Err(self.reject(
                            "EXN-TYPE",
                            format!("{} requires binary arguments", adapter.name()),
                            &argument.span,
                        ));
                    }
                }
                self.record_capability(Capability::CHECKED_GRAPHEMES, adapter.name());
                self.record_capability(Capability::BINARY_JARO, adapter.name());
                let error = self
                    .shapes
                    .tagged_tuple(vec![Type::ATOM, Type::Binary], "badarg");
                (
                    Type::Float,
                    ExprKind::JaroSimilarity {
                        left: Box::new(left),
                        right: Box::new(right),
                        public,
                        error,
                    },
                )
            }
            Adapter::StringMyersDifference => {
                self.record_capability(Capability::CHECKED_GRAPHEMES, adapter.name());
                let left = args.next().expect("left Myers diff argument");
                let right = args.next().expect("right Myers diff argument");
                for argument in [&left, &right] {
                    if !argument.ty.is_binary() {
                        return Err(self.reject(
                            "EXN-TYPE",
                            "String.myers_difference/2 requires binary arguments",
                            &argument.span,
                        ));
                    }
                }
                self.record_capability(Capability::TYPED_LIST, "Myers edit script");
                self.record_capability(Capability::STRING_MYERS_DIFFERENCE, adapter.name());
                let item = self.shapes.tuple(vec![Type::ATOM, Type::Binary]);
                (
                    self.shapes.list(Some(item)),
                    ExprKind::StringMyersDifference(Box::new(left), Box::new(right)),
                )
            }
            Adapter::Ets(operation) => return self.lower_ets(operation, args.collect(), span),
            Adapter::GlobalName(op) => return self.global_name(op, args.collect(), span),
            Adapter::BinaryFunction(label) => {
                let (_, function) = label
                    .split_once('.')
                    .expect("registered binary adapter module");
                let (name, _) = function
                    .split_once('/')
                    .expect("registered binary adapter arity");
                let helper = FunctionId::new("ExNative.Native.ErlangBinary", name, args.len());
                return self.lower_call(helper, None, args.collect(), span);
            }
            Adapter::Filename { operation, path } => self.lower_filename(operation, path, args)?,
            Adapter::KernelPathFunction(label) => {
                let (name, _) = label["Kernel.".len()..]
                    .split_once('/')
                    .expect("registered Kernel path adapter arity");
                let helper = FunctionId::new("ExNative.Native.KernelPaths", name, args.len());
                return self.lower_call(helper, None, args.collect(), span);
            }
            Adapter::AccessFunction(label) => {
                let (name, _) = label["Access.".len()..]
                    .split_once('/')
                    .expect("registered Access adapter arity");
                let args: Vec<_> = args.collect();
                self.reject_struct_access(&args[0], label)?;
                let helper = FunctionId::new("ExNative.Native.Access", name, args.len());
                return self.lower_call(helper, None, args, span);
            }
            Adapter::StringUnicodeFunction(label) => {
                let (name, _) = label["String.".len()..]
                    .split_once('/')
                    .expect("registered string adapter arity");
                let helper = FunctionId::new("ExNative.Native.StringUnicode", name, args.len());
                return self.lower_call(helper, None, args.collect(), span);
            }
            Adapter::StringReplace { .. } => {
                let helper =
                    FunctionId::new("ExNative.Native.StringReplace", "replace", args.len());
                return self.lower_call(helper, None, args.collect(), span);
            }
            Adapter::StringUtf8(operation) => (
                operation.output(&mut self.shapes),
                ExprKind::StringUtf8 {
                    operation,
                    arguments: args.collect(),
                },
            ),
            Adapter::StringSplitter { .. } => {
                let helper =
                    FunctionId::new("ExNative.Native.StringSplitter", "splitter", args.len());
                return self.lower_call(helper, None, args.collect(), span);
            }
            Adapter::RegistryFunction(label) => {
                let (name, _) = label["Registry.".len()..]
                    .split_once('/')
                    .expect("Registry arity");
                let mut args: Vec<_> = args.collect();
                if name == "select" {
                    let Ok([registry, specification]) = <[TypedExpr; 2]>::try_from(args) else {
                        unreachable!("resolved Registry.select arity");
                    };
                    return self.registry_select(registry, specification, span);
                }
                if name == "dispatch" {
                    let dispatcher = self.registry_dispatcher(args.remove(2))?;
                    args.insert(2, dispatcher);
                }
                let helper = FunctionId::new("ExNative.Native.Registry", name, args.len());
                return self.lower_call(helper, None, args, span);
            }
            Adapter::CompileBinaryPattern => {
                let value = args.next().expect("resolved binary pattern arity");
                let reference = self.shapes.binary_pattern_reference();
                (
                    self.shapes.tuple(vec![Type::ATOM, reference]),
                    ExprKind::CompileBinaryPattern(Box::new(value)),
                )
            }
            Adapter::BinaryPatternNeedles => {
                let tag = Box::new(args.next().expect("resolved binary pattern tag"));
                let reference = Box::new(args.next().expect("resolved binary pattern reference"));
                let reference_type = self.shapes.binary_pattern_reference();
                (
                    self.shapes.list(Some(Type::Binary)),
                    ExprKind::BinaryPatternNeedles {
                        tag,
                        reference,
                        reference_type,
                    },
                )
            }
            Adapter::BinaryMatch(kind) => self.binary_match(args.collect(), kind),
            Adapter::UnicodeConversion(conversion) => self.unicode_conversion(conversion, args)?,
            Adapter::UnicodeNormalization(form) => {
                let value = args.next().expect("resolved Unicode normalization arity");
                if !value.ty.is_binary() {
                    return Err(self.reject(
                        "EXN-TYPE",
                        format!(
                            "{} requires UTF-8 binary input in the native runtime",
                            form.name()
                        ),
                        &value.span,
                    ));
                }
                let error_tuple = self
                    .shapes
                    .tuple(vec![Type::ATOM, Type::Binary, Type::Binary]);
                (
                    self.shapes.union([Type::Binary, error_tuple]),
                    ExprKind::UnicodeNormalization {
                        form,
                        value: Box::new(value),
                        error_tuple,
                    },
                )
            }
            Adapter::Grapheme(operation) => {
                let value = args.next().expect("resolved string operation arity");
                if !value.ty.is_binary() {
                    return Err(self.reject(
                        "EXN-TYPE",
                        format!("{} requires a binary", operation.name()),
                        &value.span,
                    ));
                }
                let ty = match operation {
                    GraphemeOp::Length => Type::Integer,
                    GraphemeOp::Reverse => Type::Binary,
                    GraphemeOp::Split | GraphemeOp::Codepoints => {
                        self.shapes.list(Some(Type::Binary))
                    }
                    GraphemeOp::First | GraphemeOp::Last => {
                        self.shapes.union([Type::ATOM, Type::Binary])
                    }
                    GraphemeOp::Next | GraphemeOp::NextSize | GraphemeOp::NextCodepoint => {
                        let first = if operation == GraphemeOp::NextSize {
                            Type::Integer
                        } else {
                            Type::Binary
                        };
                        let tuple = self.shapes.tuple(vec![first, Type::Binary]);
                        self.shapes.union([Type::ATOM, tuple])
                    }
                };
                if !matches!(
                    operation,
                    GraphemeOp::Length | GraphemeOp::Codepoints | GraphemeOp::NextCodepoint
                ) {
                    self.record_capability(Capability::GRAPHEME_SLICES, operation.name());
                }
                if !matches!(
                    operation,
                    GraphemeOp::Codepoints | GraphemeOp::NextCodepoint
                ) {
                    self.record_capability(Capability::CHECKED_GRAPHEMES, operation.name());
                }
                (ty, ExprKind::Grapheme(operation, Box::new(value)))
            }
            Adapter::ErlangStringLength => {
                let value = args.next().expect("resolved string length source");
                return self.erlang_string_length(value);
            }
            Adapter::UnicodeGrapheme => {
                let value = args.next().expect("resolved Unicode grapheme source");
                if self.shapes.is_empty_list(value.ty) {
                    return Ok((value.ty, value.kind));
                }
                if self.shapes.alternatives(&value.ty).iter().all(|&member| {
                    matches!(
                        self.shapes.list_element(member),
                        Some(None | Some(Type::Integer))
                    )
                }) {
                    self.record_capability(Capability::TYPED_LIST, adapter.name());
                    self.record_capability(Capability::RAW_CHARLIST_GRAPHEME, adapter.name());
                    let charlist = self.shapes.list(Some(Type::Integer));
                    let item = self.shapes.union([Type::Integer, charlist]);
                    let clustered = self.shapes.list(Some(item));
                    let result = self.shapes.union([charlist, clustered]);
                    return Ok((
                        result,
                        ExprKind::CharlistGrapheme {
                            value: Box::new(value),
                            charlist,
                            item,
                            clustered,
                        },
                    ));
                }
                if !value.ty.is_binary() {
                    return self.nested_unicode_grapheme(value);
                }
                self.record_capability(Capability::TYPED_LIST, adapter.name());
                self.record_capability(Capability::RAW_GRAPHEME, adapter.name());
                let charlist = self.shapes.list(Some(Type::Integer));
                let cluster = self.shapes.union([Type::Integer, charlist]);
                let pair = self.shapes.improper_cons(cluster, Type::Binary);
                let item = self.shapes.union([Type::Integer, charlist, Type::Binary]);
                let list = self.shapes.list(Some(item));
                let error = self
                    .shapes
                    .tagged_tuple(vec![Type::ATOM, Type::Binary], "error");
                (
                    self.shapes.union([pair, list, error]),
                    ExprKind::UnicodeGrapheme {
                        value: Box::new(value),
                        charlist,
                        pair,
                        list,
                        error,
                    },
                )
            }
            Adapter::UnicodeCodepoint => {
                let value = args.next().expect("resolved Unicode codepoint source");
                if !value.ty.is_binary() {
                    return self.flat_unicode_codepoint(value);
                }
                self.record_capability(Capability::TYPED_LIST, adapter.name());
                let empty = self.shapes.list(None);
                let found = self.shapes.improper_cons(Type::Integer, Type::Binary);
                let error = self
                    .shapes
                    .tagged_tuple(vec![Type::ATOM, Type::Binary], "error");
                (
                    self.shapes.union([empty, found, error]),
                    ExprKind::UnicodeCodepoint {
                        value: Box::new(value),
                        empty,
                        found,
                        error,
                    },
                )
            }
            Adapter::GraphemeRange(operation) => {
                let text = args.next().expect("resolved grapheme source");
                let index = args.next().expect("resolved grapheme index");
                let count = args.next().map(Box::new);
                let ty = match operation {
                    GraphemeRange::At => self.shapes.union([Type::ATOM, Type::Binary]),
                    GraphemeRange::SplitAt => self.shapes.tuple(vec![Type::Binary, Type::Binary]),
                    GraphemeRange::Slice => Type::Binary,
                };
                self.record_capability(Capability::GRAPHEME_RANGE, operation.name());
                self.record_capability(Capability::GRAPHEME_SLICES, operation.name());
                self.record_capability(Capability::CHECKED_GRAPHEMES, operation.name());
                (
                    ty,
                    ExprKind::GraphemeRange {
                        operation,
                        text: Box::new(text),
                        index: Box::new(index),
                        count,
                    },
                )
            }
            Adapter::Regex(call) => {
                let first = args.next().expect("resolved regex arity");
                let second = args.next().expect("resolved regex arity");
                let (regex, subject) = if call.regex_first() {
                    (first, second)
                } else {
                    (second, first)
                };
                if !subject.ty.is_binary() {
                    return Err(self.reject(
                        "EXN-TYPE",
                        "regex matching requires a binary subject",
                        &subject.span,
                    ));
                }
                let regex = if matches!(call, RegexCall::JitMatch | RegexCall::JitRun) {
                    let program = self.shapes.regex_program();
                    if !self.shapes.is_jit_regex(regex.ty) {
                        return Err(self.reject(
                            "EXN-TYPE",
                            "ExNative.Regex matching requires the result of ExNative.Regex.jit!/1 or jit/1",
                            &regex.span,
                        ));
                    }
                    TypedExpr {
                        id: format!("{}.program", regex.id),
                        span: regex.span.clone(),
                        ty: program,
                        kind: ExprKind::Project {
                            projection: Projection::StructField("program".into()),
                            value: Box::new(regex),
                        },
                    }
                } else {
                    self.regex_program_input(regex)?
                };
                let (left, right) = if call.regex_first() {
                    (regex, subject)
                } else {
                    (subject, regex)
                };
                let mut run = match call {
                    RegexCall::JitRun | RegexCall::Run | RegexCall::Scan | RegexCall::Named => {
                        Some(RegexRun::default())
                    }
                    RegexCall::RunOptions | RegexCall::ScanOptions | RegexCall::NamedOptions => {
                        self.record_capability(Capability::REGEX_RUN_OPTIONS, adapter.name());
                        let options = args.next().expect("resolved regex options arity");
                        Some(self.regex_run_options(options)?)
                    }
                    _ => None,
                };
                let result = if let Some(run) = &mut run {
                    if matches!(call, RegexCall::Named | RegexCall::NamedOptions) {
                        run.capture = RegexCapture::NamedMap;
                    }
                    self.record_capability(Capability::REGEX_CAPTURES, adapter.name());
                    let element = if matches!(run.capture, RegexCapture::None) {
                        None
                    } else if run.indices {
                        Some(self.shapes.tuple(vec![Type::Integer; 2]))
                    } else {
                        Some(Type::Binary)
                    };
                    let captures = if matches!(run.capture, RegexCapture::NamedMap) {
                        self.shapes.map(Some((
                            Type::Binary,
                            element.expect("map capture value type"),
                        )))
                    } else {
                        self.shapes.list(element)
                    };
                    if call.scans_all() {
                        self.record_capability(Capability::REGEX_SCAN, adapter.name());
                        self.shapes
                            .list((!matches!(run.capture, RegexCapture::None)).then_some(captures))
                    } else {
                        self.shapes.union([Type::ATOM, captures])
                    }
                } else {
                    Type::ATOM
                };
                (
                    result,
                    ExprKind::Regex {
                        left: Box::new(left),
                        right: Box::new(right),
                        call,
                        run,
                    },
                )
            }
            Adapter::RegexField { options } => {
                let regex = args.next().expect("resolved Regex metadata arity");
                let field = if options { "opts" } else { "source" };
                let types: Option<Vec<_>> = self
                    .shapes
                    .alternatives(&regex.ty)
                    .iter()
                    .map(|&ty| {
                        let Some(Shape::Struct { module, fields, .. }) = self.shapes.get(ty) else {
                            return None;
                        };
                        if module != "Elixir.Regex" {
                            return None;
                        }
                        fields
                            .iter()
                            .find_map(|(name, ty)| (name == field).then_some(*ty))
                    })
                    .collect();
                let types = types.ok_or_else(|| {
                    self.reject(
                        "EXN-TYPE",
                        format!("{} requires a Regex value", adapter.name()),
                        &regex.span,
                    )
                })?;
                (
                    self.shapes.union(types),
                    ExprKind::Project {
                        value: Box::new(regex),
                        projection: Projection::StructField(field.into()),
                    },
                )
            }
            Adapter::RegexNames => {
                let regex = args.next().expect("resolved Regex.names arity");
                let regex = self.regex_program_input(regex)?;
                self.record_capability(Capability::REGEX_CAPTURES, adapter.name());
                (
                    self.shapes.list(Some(Type::Binary)),
                    ExprKind::RegexNames(Box::new(regex)),
                )
            }
            Adapter::RegexPattern => {
                let pattern = self.regex_program_input(args.next().expect("resolved regex"))?;
                (pattern.ty, pattern.kind)
            }
            Adapter::RegexInspect => {
                let pattern = args.next().expect("resolved regex inspection pattern");
                let item = args.next().expect("resolved regex inspection item");
                self.inspect_regex_pattern(pattern, item, span)
            }
            Adapter::RegexRawRun { .. } => {
                let subject = args.next().expect("resolved regex subject");
                let pattern = args.next().expect("resolved regex pattern");
                self.lower_raw_regex_run(subject, pattern, args.next(), span)?
            }
            Adapter::RegexJit | Adapter::RegexTryJit => {
                self.record_capability(Capability::REGEX_JIT, adapter.name());
                let pattern = args.next().expect("resolved regex JIT pattern");
                let pattern = self.regex_program_input(pattern)?;
                let handle = self.shapes.struct_type(
                    "Elixir.ExNative.Regex".into(),
                    vec![("program".into(), pattern.ty)],
                    &["program".into()],
                );
                let (ty, result) = if matches!(adapter, Adapter::RegexJit) {
                    (handle, None)
                } else {
                    let success = self.shapes.tuple(vec![Type::ATOM, handle]);
                    let failure = self.shapes.tuple(vec![Type::ATOM, Type::Binary]);
                    (
                        self.shapes
                            .union_with_tags([(success, Some("ok")), (failure, Some("error"))]),
                        Some(RegexCompileResult { success, failure }),
                    )
                };
                (ty, ExprKind::RegexJit(Box::new(pattern), result))
            }
            Adapter::RegexImport => {
                let pattern = args.next().expect("resolved regex import pattern");
                self.import_regex_pattern(pattern, span)
            }
            Adapter::RegexLoaded => {
                let pattern = args.next().expect("resolved regex pattern");
                if !matches!(self.shapes.get(pattern.ty), Some(Shape::RegexProgram)) {
                    return Err(self.reject(
                        "EXN-TYPE",
                        "expected a compiled regular expression",
                        &pattern.span,
                    ));
                }
                (Type::ATOM, ExprKind::RegexProgramLoaded(Box::new(pattern)))
            }
            Adapter::RegexEscape => {
                let value = args.next().expect("resolved Regex.escape arity");
                if !value.ty.is_binary() {
                    return Err(self.reject(
                        "EXN-TYPE",
                        "Regex.escape/1 requires a binary",
                        &value.span,
                    ));
                }
                (Type::Binary, ExprKind::RegexEscape(Box::new(value)))
            }
            Adapter::RegexReplace { options } => {
                let regex = args.next().expect("resolved Regex.replace pattern");
                let subject = args.next().expect("resolved Regex.replace text");
                let replacement = args.next().expect("resolved Regex.replace replacement");
                if !subject.ty.is_binary() {
                    return Err(self.reject(
                        "EXN-TYPE",
                        "Regex.replace requires a binary subject",
                        &subject.span,
                    ));
                }
                let global = if options {
                    self.regex_replacement_global(
                        &args.next().expect("resolved Regex.replace options"),
                    )?
                } else {
                    true
                };
                let regex = self.regex_program_input(regex)?;
                let callback = if replacement.ty.is_binary() {
                    None
                } else {
                    Some(self.regex_replacement_callback(&replacement, span)?)
                };
                self.record_capability(Capability::REGEX_REPLACE, adapter.name());
                (
                    Type::Binary,
                    ExprKind::RegexReplace {
                        arguments: Box::new([regex, subject, replacement]),
                        callback,
                        global,
                    },
                )
            }
            Adapter::CompileRegex {
                raising, erlang, ..
            } => {
                let source = args.next().expect("resolved regex compile arity");
                if !source.ty.is_binary() {
                    return Err(self.reject(
                        "EXN-TYPE",
                        format!("{} requires a binary pattern", adapter.name()),
                        &source.span,
                    ));
                }
                let options = if let Some(value) = args.next() {
                    let options = match &value.kind {
                        ExprKind::Binary(modifiers) if !erlang => {
                            match regex_modifiers(modifiers) {
                                Ok(options) => Some(options),
                                Err(unrecognized) if !raising => {
                                    return Ok(self.invalid_regex_modifiers(
                                        source,
                                        unrecognized,
                                        span,
                                    ));
                                }
                                Err(_) => None,
                            }
                        }
                        ExprKind::List { items, tail: None } => {
                            items.iter().map(regex_compile_option).collect()
                        }
                        _ => None,
                    };
                    options.ok_or_else(|| {
                        self.reject(
                            "EXN-UNSUPPORTED",
                            format!(
                                "{} requires supported literal regex options",
                                adapter.name()
                            ),
                            &value.span,
                        )
                    })?
                } else {
                    Vec::new()
                };
                self.record_capability(Capability::REGEX, adapter.name());
                self.compiled_regex(source, options, raising, erlang, span)
            }
            Adapter::ListChars => {
                let value = args.next().expect("resolved List.Chars arity");
                return self.list_chars(value);
            }
            Adapter::StringChars => {
                let value = args.next().expect("resolved String.Chars arity");
                return self.string_chars(value);
            }
            Adapter::OptionalStringChars => {
                let value = args.next().expect("resolved optional String.Chars arity");
                return self.optional_string_chars(value);
            }
            Adapter::AtomSpelling => {
                let context = args.next().expect("resolved atom spelling context");
                let atom = args.next().expect("resolved atom spelling argument");
                let mode = match self.literal_module(&context).as_deref() {
                    Some("literal") => AtomSpelling::Literal,
                    Some("key") => AtomSpelling::Key,
                    Some("remote_call") => AtomSpelling::RemoteCall,
                    _ => {
                        return Err(self.reject(
                            "EXN-TYPE",
                            "native atom spelling requires a literal source format",
                            &context.span,
                        ));
                    }
                };
                if !atom.ty.is_atom() {
                    return Err(self.reject(
                        "EXN-TYPE",
                        "native atom spelling requires an atom",
                        &atom.span,
                    ));
                }
                (Type::Binary, ExprKind::AtomSpelling(mode, Box::new(atom)))
            }
            Adapter::MfaText => {
                let module = args.next().expect("resolved MFA module");
                let function = args.next().expect("resolved MFA function");
                let suffix = args.next().expect("resolved MFA suffix");
                if !matches!(
                    [module.ty, function.ty, suffix.ty],
                    [Type::Atom(_), Type::Atom(_), Type::Binary]
                ) {
                    return Err(self.reject(
                        "EXN-TYPE",
                        "native MFA formatting requires two atoms and a binary suffix",
                        span,
                    ));
                }
                self.record_capability(Capability::SCALAR_INSPECTION, adapter.name());
                (
                    Type::Binary,
                    ExprKind::MfaText {
                        module: Box::new(module),
                        function: Box::new(function),
                        suffix: Box::new(suffix),
                    },
                )
            }
            Adapter::FloatParse => {
                let value = args.next().expect("resolved Float.parse arity");
                if !value.ty.is_binary() {
                    return Err(self.reject(
                        "EXN-TYPE",
                        "Float.parse/1 requires a binary",
                        &value.span,
                    ));
                }
                let parsed = self.shapes.tuple(vec![Type::Float, Type::Binary]);
                (
                    self.shapes.union([Type::ATOM, parsed]),
                    ExprKind::FloatParse {
                        value: Box::new(value),
                        parsed,
                    },
                )
            }
            Adapter::Round => {
                let value = args.next().expect("resolved round arity");
                if value.ty.is_integer() {
                    return Ok((value.ty, value.kind));
                }
                if !self
                    .shapes
                    .alternatives(&value.ty)
                    .iter()
                    .all(|ty| matches!(ty, Type::Float | Type::Integer))
                {
                    return Err(self.reject(
                        "EXN-TYPE",
                        "Kernel.round/1 requires a number",
                        &value.span,
                    ));
                }
                self.record_capability(Capability::FLOAT_ROUND, adapter.name());
                (Type::Integer, ExprKind::RoundFloat(Box::new(value)))
            }
            Adapter::FloatScientific { list } => {
                let value = args.next().expect("resolved float formatting arity");
                if !value.ty.is_float() {
                    return Err(self.reject(
                        "EXN-TYPE",
                        format!("{} requires a float", adapter.name()),
                        &value.span,
                    ));
                }
                self.record_capability(Capability::FLOAT_SCIENTIFIC, adapter.name());
                let id = format!("{}.text", value.id);
                let text = ExprKind::FloatScientific(Box::new(value));
                if list {
                    // The text is ASCII, so its charlist is float_to_list's.
                    self.record_capability(Capability::UTF8_CHARDATA, adapter.name());
                    let text = TypedExpr {
                        id,
                        span: span.clone(),
                        ty: Type::Binary,
                        kind: text,
                    };
                    (
                        self.shapes.list(Some(Type::Integer)),
                        ExprKind::StringToCharlist(Box::new(text)),
                    )
                } else {
                    (Type::Binary, text)
                }
            }
            Adapter::FloatToString { erlang } => {
                let value = args.next().expect("resolved float formatting arity");
                if !value.ty.is_float() {
                    return Err(self.reject(
                        "EXN-TYPE",
                        format!("{} requires a float", adapter.name()),
                        &value.span,
                    ));
                }
                if erlang {
                    let options = args.next().expect("resolved float options arity");
                    let short = matches!(options.kind, ExprKind::List { items, tail: None }
                        if matches!(items.as_slice(), [TypedExpr { kind: ExprKind::Atom(name), .. }] if name == "short"));
                    if !short {
                        return Err(self.reject(
                            "EXN-CALL",
                            "native float_to_binary/2 requires the literal [:short] option list",
                            &options.span,
                        ));
                    }
                }
                (Type::Binary, ExprKind::StringChars(Box::new(value)))
            }
            Adapter::SplitWords => {
                let value = args.next().expect("resolved String.split arity");
                if !value.ty.is_binary() {
                    return Err(self.reject(
                        "EXN-TYPE",
                        "String.split/1 requires a binary",
                        &value.span,
                    ));
                }
                (
                    self.shapes.list(Some(Type::Binary)),
                    ExprKind::SplitWords(Box::new(value)),
                )
            }
            Adapter::StringMatch(operation) => {
                let subject = args.next().expect("resolved string match subject");
                let patterns = args.next().expect("resolved string match pattern");
                let valid_pattern = self.shapes.alternatives(&patterns.ty).iter().all(|&ty| {
                    ty.is_binary()
                        || matches!(
                            self.shapes.list_element(ty),
                            Some(None | Some(Type::Binary))
                        )
                });
                if !subject.ty.is_binary() || !valid_pattern {
                    return Err(self.reject(
                        "EXN-TYPE",
                        format!(
                            "{} requires a binary subject and a binary or list of binaries",
                            adapter.name()
                        ),
                        span,
                    ));
                }
                (
                    Type::ATOM,
                    ExprKind::StringMatch(operation, Box::new(subject), Box::new(patterns)),
                )
            }
            Adapter::ReplacePrefix => {
                let subject = args.next().expect("resolved String.replace_prefix subject");
                let prefix = args.next().expect("resolved String.replace_prefix prefix");
                let replacement = args
                    .next()
                    .expect("resolved String.replace_prefix replacement");
                if [subject.ty, prefix.ty, replacement.ty]
                    .iter()
                    .any(|&ty| !ty.is_binary())
                {
                    return Err(self.reject(
                        "EXN-TYPE",
                        "String.replace_prefix/3 requires binary arguments",
                        span,
                    ));
                }
                (
                    Type::Binary,
                    ExprKind::ReplacePrefix {
                        subject: Box::new(subject),
                        prefix: Box::new(prefix),
                        replacement: Box::new(replacement),
                    },
                )
            }
            Adapter::SplitPattern { regex_first, .. } => {
                let first = args.next().expect("resolved split first argument");
                let second = args.next().expect("resolved split second argument");
                let (text, pattern) = if regex_first {
                    (second, first)
                } else {
                    (first, second)
                };
                if !text.ty.is_binary() {
                    return Err(self.reject(
                        "EXN-TYPE",
                        format!("{} requires a binary subject", adapter.name()),
                        &text.span,
                    ));
                }
                let patterns = self.shapes.alternatives(&pattern.ty);
                let uses_list = patterns.iter().any(|&ty| self.is_split_pattern_list(ty));
                let uses_binary = patterns.iter().any(|ty| ty.is_binary());
                let regex = regex_first
                    || patterns
                        .iter()
                        .any(|&ty| !ty.is_binary() && !self.is_split_pattern_list(ty));
                let option_list = args.next();
                let result = self.shapes.list(Some(Type::Binary));
                if regex {
                    let options = self.split_options(option_list.as_ref(), true, adapter.name())?;
                    let regex = self.regex_program_input(pattern)?;
                    self.record_capability(Capability::REGEX, adapter.name());
                    self.record_capability(Capability::REGEX_SPLIT, adapter.name());
                    return Ok((
                        result,
                        ExprKind::RegexSplit {
                            text: Box::new(text),
                            regex: Box::new(regex),
                            options,
                            regex_first,
                        },
                    ));
                }
                let options = match self.split_options(option_list.as_ref(), false, adapter.name())
                {
                    Ok(options) => StringSplitSettings::Static {
                        parts: options.parts,
                        trim: options.trim,
                    },
                    Err(error) => {
                        let Some(option_list) = option_list else {
                            return Err(error);
                        };
                        self.record_capability(Capability::SPLIT_KEYWORD_OPTIONS, adapter.name());
                        StringSplitSettings::Keyword(Box::new(option_list))
                    }
                };
                self.record_capability(Capability::SPLIT_BINARY_PATTERN, adapter.name());
                let empty_pattern = uses_binary
                    && !matches!(&pattern.kind, ExprKind::Binary(bytes) if !bytes.is_empty());
                if uses_list {
                    self.record_capability(Capability::SPLIT_PATTERN_LIST, adapter.name());
                }
                if empty_pattern {
                    self.record_capability(Capability::UNICODE_GRAPHEME, adapter.name());
                    self.record_capability(Capability::SPLIT_GRAPHEME_PATTERN, adapter.name());
                    self.record_capability(Capability::CHECKED_GRAPHEMES, adapter.name());
                }
                (
                    result,
                    ExprKind::SplitPattern {
                        text: Box::new(text),
                        pattern: Box::new(pattern),
                        options,
                        empty_pattern,
                    },
                )
            }
            Adapter::BinaryContains => (
                Type::ATOM,
                ExprKind::StringMatch(
                    StringMatch::Contains,
                    Box::new(args.next().expect("resolved binary match arity")),
                    Box::new(args.next().expect("resolved binary match arity")),
                ),
            ),
            Adapter::ListToString | Adapter::ListToCharlist => {
                let to_charlist = matches!(adapter, Adapter::ListToCharlist);
                let argument = args.next().expect("resolved List conversion arity");
                if self.shapes.contains_cons_result(argument.ty) {
                    let name = if to_charlist {
                        "recursive_charlist"
                    } else {
                        "recursive_string"
                    };
                    let helper = FunctionId::new("ExNative.Native.ListUnicode", name, 1);
                    return self.lower_call(helper, None, vec![argument], span);
                }
                let argument_types = self.shapes.alternatives(&argument.ty);
                if argument_types
                    .iter()
                    .any(|&ty| self.shapes.unicode_improper_depth(ty).0 > 0)
                    && argument_types
                        .iter()
                        .all(|&ty| self.shapes.is_elixir_list(ty))
                {
                    let name = if to_charlist {
                        "to_charlist"
                    } else {
                        "to_string"
                    };
                    let helper = FunctionId::new("ExNative.Native.ListUnicode", name, 1);
                    return self.lower_call(helper, None, vec![argument], span);
                }
                if self.shapes.is_list_domain(argument.ty) && !self.shapes.is_chardata(argument.ty)
                {
                    let name = if to_charlist {
                        "to_charlist"
                    } else {
                        "to_string"
                    };
                    let function = FunctionId::new("List", name, 1);
                    return self.lower_call(function, None, vec![argument], span);
                }
                let mode = if to_charlist {
                    ChardataMode::Charlist
                } else {
                    ChardataMode::Binary
                };
                let value = self.chardata_value(argument, mode)?;
                if to_charlist {
                    (
                        self.shapes.list(Some(Type::Integer)),
                        ExprKind::StringToCharlist(Box::new(value)),
                    )
                } else {
                    (value.ty, value.kind)
                }
            }
            Adapter::StringCase { transform, .. } => {
                let value = args.next().expect("resolved string case arity");
                if !value.ty.is_binary() {
                    return Err(self.reject(
                        "EXN-TYPE",
                        format!("{} requires a binary", adapter.name()),
                        &value.span,
                    ));
                }
                let mode = match args.next() {
                    None => StringCaseMode::Default,
                    Some(option) => match &option.kind {
                        ExprKind::Atom(mode) if mode == "default" => StringCaseMode::Default,
                        ExprKind::Atom(mode) if mode == "ascii" => StringCaseMode::Ascii,
                        ExprKind::Atom(mode) if mode == "greek" => StringCaseMode::Greek,
                        ExprKind::Atom(mode) if mode == "turkic" => StringCaseMode::Turkic,
                        _ => {
                            let method = match transform {
                                StringCaseTransform::Lower => "downcase",
                                StringCaseTransform::Upper => "upcase",
                                StringCaseTransform::Capitalize => "capitalize",
                                StringCaseTransform::OtpUpper
                                | StringCaseTransform::OtpLower
                                | StringCaseTransform::OtpFold => {
                                    unreachable!("OTP casing has no mode argument")
                                }
                            };
                            let helper = FunctionId::new("ExNative.Native.StringCase", method, 2);
                            return self.lower_call(helper, None, vec![value, option], span);
                        }
                    },
                };
                let uppercase = transform == StringCaseTransform::Upper;
                if mode != StringCaseMode::Ascii {
                    let tables = match transform {
                        StringCaseTransform::OtpUpper => Capability::OTP_UPPER,
                        StringCaseTransform::OtpLower => Capability::OTP_LOWER,
                        StringCaseTransform::OtpFold => Capability::OTP_FOLD,
                        StringCaseTransform::Upper => Capability::UNICODE_UPCASE,
                        StringCaseTransform::Lower | StringCaseTransform::Capitalize => {
                            Capability::UNICODE_DOWNCASE
                        }
                    };
                    self.record_capability(tables, adapter.name());
                    if !uppercase && mode == StringCaseMode::Greek {
                        self.record_capability(Capability::GREEK_FINAL_SIGMA, adapter.name());
                    }
                }
                if transform == StringCaseTransform::Capitalize {
                    if mode == StringCaseMode::Ascii {
                        self.record_capability(Capability::ASCII_CAPITALIZE, adapter.name());
                    } else {
                        self.record_capability(Capability::BINARY_CAPITALIZE, adapter.name());
                        self.record_capability(Capability::BINARY_TITLECASE, adapter.name());
                        self.record_capability(Capability::CHECKED_GRAPHEMES, adapter.name());
                    }
                }
                (
                    Type::Binary,
                    ExprKind::StringCase {
                        value: Box::new(value),
                        transform,
                        mode,
                    },
                )
            }
            Adapter::TrimWhitespace(operation) => {
                let value = args.next().expect("resolved String trim arity");
                if !value.ty.is_binary() {
                    return Err(self.reject(
                        "EXN-TYPE",
                        format!("{} requires a binary", adapter.name()),
                        &value.span,
                    ));
                }
                (
                    Type::Binary,
                    ExprKind::TrimWhitespace(operation, Box::new(value)),
                )
            }
            Adapter::TrimPattern(operation) => {
                let text = args.next().expect("resolved String trim arity");
                let pattern = args.next().expect("resolved String trim arity");
                for argument in [&text, &pattern] {
                    if !argument.ty.is_binary() {
                        return Err(self.reject(
                            "EXN-TYPE",
                            format!("{} requires binary arguments", adapter.name()),
                            &argument.span,
                        ));
                    }
                }
                (
                    Type::Binary,
                    ExprKind::TrimPattern(operation, Box::new(text), Box::new(pattern)),
                )
            }
            Adapter::Iterate(Iteration::EnumMapJoin) => {
                let source = args.next().expect("resolved Enum.map_join input");
                let separator = args.next().expect("resolved Enum.map_join separator");
                let mapper = args.next().expect("resolved Enum.map_join callback");
                return self.map_join([source, separator, mapper], span);
            }
            Adapter::Iterate(operation) => {
                let first = args.next().expect("resolved iteration arity");
                let second = args.next().expect("resolved iteration arity");
                return self.iterate([first, second], operation, span, false);
            }
            Adapter::ListMember => {
                let value = args.next().expect("resolved membership needle");
                let list = args.next().expect("resolved membership list");
                if !self.shapes.is_list_domain(list.ty) {
                    return Err(self.reject(
                        "EXN-TYPE",
                        "native lists.member/2 requires a typed proper list",
                        &list.span,
                    ));
                }
                (
                    Type::ATOM,
                    ExprKind::ListMember(Box::new(value), Box::new(list)),
                )
            }
            Adapter::ListImproper => (
                Type::ATOM,
                ExprKind::ListImproper(Box::new(
                    args.next().expect("resolved List.improper? arity"),
                )),
            ),
            Adapter::ListDedup => {
                let value = args.next().expect("resolved Enum.dedup arity");
                let Some((domain, element)) = self.list_domain(value.ty) else {
                    return Err(self.reject(
                        "EXN-TYPE",
                        "Enum.dedup/1 requires a typed proper list",
                        &value.span,
                    ));
                };
                (
                    self.shapes.list(element),
                    ExprKind::ListDedup {
                        value: Box::new(value),
                        domain,
                        element,
                    },
                )
            }
            Adapter::ListKeySort => return self.list_keysort(args.collect(), span),
            Adapter::ListKeyMap => return self.list_keymap(args.collect(), span),
            Adapter::ListToTuple => {
                let list = args.next().expect("resolved list to tuple argument");
                return self.tuple_from_list(list, span);
            }
            Adapter::ListToTupleWidth(width) => {
                let list = args.next().expect("resolved list to tuple argument");
                return self.tuple_from_list_width(list, width, span);
            }
            Adapter::ListWrap => {
                let value = args.next().expect("resolved List.wrap arity");
                let members = self.shapes.alternatives(&value.ty).to_vec();
                let results: Vec<_> = members
                    .into_iter()
                    .map(|member| {
                        if self.shapes.is_elixir_list(member) {
                            member
                        } else {
                            self.shapes.list(Some(member))
                        }
                    })
                    .collect();
                let ty = self.shapes.union(results.iter().copied());
                (
                    ty,
                    ExprKind::ListWrap {
                        value: Box::new(value),
                        results,
                    },
                )
            }
            Adapter::ListPredicate(operation) => {
                let source = args.next().expect("resolved list predicate arity");
                let predicate = args.next().expect("resolved list predicate arity");
                self.list_predicate(operation, source, predicate, span)?
            }
            Adapter::CollectionZip("List.zip/1") => {
                return self.list_zip(args.next().expect("resolved List.zip arity"), span);
            }
            Adapter::CollectionZip(label @ ("Enum.zip/1" | "Stream.zip/1")) => {
                let sources = args.next().expect("resolved grouped zip arity");
                return self.zip_tuple_group(label.starts_with("Enum."), sources, span);
            }
            Adapter::CollectionChunk(label) | Adapter::CollectionZip(label) => {
                let (module, method) = label.split_once('.').expect("registered collection module");
                let (name, _) = method.split_once('/').expect("registered collection arity");
                let name = if module == "Enum" {
                    format!("enum_{name}")
                } else {
                    name.to_owned()
                };
                let module = match adapter {
                    Adapter::CollectionChunk(_) => "ExNative.Native.StreamChunks",
                    Adapter::CollectionZip(
                        "Enum.zip_with/2" | "Enum.zip_reduce/3" | "Stream.zip_with/2",
                    ) => "ExNative.Native.StreamZipGroup",
                    Adapter::CollectionZip(_) => "ExNative.Native.StreamZipPair",
                    _ => unreachable!(),
                };
                let helper = FunctionId::new(module, &name, args.len());
                return self.lower_call(helper, None, args.collect(), span);
            }
            Adapter::MapSetFromSource(label) => {
                let method = label
                    .strip_prefix("MapSet.")
                    .and_then(|label| label.split_once('/').map(|(name, _arity)| name))
                    .expect("registered MapSet helper label");
                let source = FunctionId::new("ExNative.Native.MapSet", method, args.len());
                return self.lower_call(source, None, args.collect(), span);
            }
            Adapter::CollectionInto(label) => return self.lower_collection_into(label, args, span),
            Adapter::EnumFromSource(label)
            | Adapter::EnumFinite(label)
            | Adapter::EnumOrdering(label)
            | Adapter::EnumIndexing(label)
            | Adapter::EnumExtrema(label) => {
                let method = label
                    .strip_prefix("Enum.")
                    .and_then(|label| label.split_once('/').map(|(name, _arity)| name))
                    .expect("registered Enum adapter label");
                let module = match adapter {
                    Adapter::EnumFinite(_) if matches!(method, "random" | "take_random") => {
                        "ExNative.Native.EnumRandom"
                    }
                    Adapter::EnumFinite(_) => "ExNative.Native.EnumFinite",
                    Adapter::EnumOrdering(_) => "ExNative.Native.EnumOrdering",
                    Adapter::EnumIndexing(_) if method == "slide" => "ExNative.Native.EnumSlide",
                    Adapter::EnumIndexing(_) => "ExNative.Native.EnumIndexing",
                    Adapter::EnumExtrema(_) => "ExNative.Native.EnumExtrema",
                    _ => "ExNative.Native.EnumConsumers",
                };
                if matches!(adapter, Adapter::EnumExtrema(_)) {
                    return self.enum_extrema(method, args.collect(), span);
                }
                if matches!(adapter, Adapter::EnumOrdering(_))
                    && matches!(method, "sort" | "sort_by")
                {
                    return self.enum_ordering(method, args.collect(), span);
                }
                let consumer = FunctionId::new(module, method, args.len());
                return self.lower_call(consumer, None, args.collect(), span);
            }
            Adapter::StreamCycleTimers(label) => {
                let name = label
                    .strip_prefix("Stream.")
                    .and_then(|label| label.split_once('/').map(|(name, _)| name))
                    .expect("registered Stream source label");
                let name = if name == "cycle" && self.shapes.is_list_domain(args.as_slice()[0].ty) {
                    "cycle_list"
                } else {
                    name
                };
                let source = FunctionId::new("ExNative.Native.StreamCycleTimers", name, args.len());
                return self.lower_call(source, None, args.collect(), span);
            }
            Adapter::EnumReduce => {
                let mut source = args.next().expect("resolved Enum.reduce arity");
                let initial = args.next().expect("resolved Enum.reduce arity");
                let callee = args.next().expect("resolved Enum.reduce arity");
                if matches!(self.shapes.get(source.ty), Some(Shape::Struct { module, .. }) if module == "Elixir.MapSet")
                {
                    let id = source.id.clone();
                    let list = FunctionId::new("MapSet", "to_list", 1);
                    let adapter = self.resolve_call(&list, true, span)?;
                    let (ty, kind) = self.lower_call(list, adapter, vec![source], span)?;
                    source = TypedExpr {
                        id,
                        span: span.clone(),
                        ty,
                        kind,
                    };
                }
                return self.reduce_elements([source, initial, callee], span);
            }
            Adapter::ListAccess(operation) => {
                let value = args.next().expect("resolved list access arity");
                self.list_access(operation, value)
            }
            Adapter::BooleanNot => (
                Type::ATOM,
                ExprKind::BooleanNot(Box::new(args.next().expect("resolved not arity"))),
            ),
            Adapter::HasFunctionArity => {
                let function = args.next().expect("resolved function value");
                let arity = args.next().expect("resolved function arity");
                (
                    Type::ATOM,
                    ExprKind::HasFunctionArity(Box::new(function), Box::new(arity)),
                )
            }
            Adapter::FunctionIdentity => {
                let value = args.next().expect("resolved identity argument");
                (value.ty, value.kind)
            }
            Adapter::FunctionInfo { .. } => {
                let function = args.next().expect("resolved fun_info arity");
                let field = args.next().expect("resolved fun_info arity");
                return self.lower_function_field(function, field, span);
            }
            Adapter::FunctionApply => {
                let function = args.next().expect("resolved apply function");
                let arguments = args.next().expect("resolved apply list");
                self.apply_values(function, arguments, span)?
            }
            Adapter::FunctionMfa => {
                let function = args.next().expect("resolved fun_info_mfa arity");
                return self.lower_callable_info(function, function_info::CallableInfo::Mfa, span);
            }
            Adapter::FunctionCapture { .. } => return self.lower_make_fun(args.collect(), span),
            Adapter::FunctionExported => {
                return self.lower_function_exported(args.collect(), span);
            }
            Adapter::EnsureModule { api, predicate } => {
                let module = args.next().expect("resolved Code module query arity");
                return self.ensure_module(module, api, predicate, span);
            }
            Adapter::CalendarCallback(callback) => {
                return self.lower_calendar_callback(callback, args.collect(), span);
            }
            Adapter::MfaApply => {
                let module = args.next().expect("resolved apply module");
                let function = args.next().expect("resolved apply function");
                let arguments = args.next().expect("resolved apply argument list");
                self.apply_mfa(module, function, arguments, span)?
            }
            Adapter::MessageException(kind) => {
                self.message_exception(kind, args.next().expect("resolved exception options"))?
            }
            Adapter::NormalizeRaise => {
                let reason = args.next().expect("resolved Kernel.Utils.raise argument");
                if reason.ty.is_binary() {
                    self.message_exception(RaiseKind::Runtime, reason)?
                } else if reason.ty.is_atom() {
                    self.exception_module(reason, span)?
                } else if matches!(self.shapes.get(reason.ty), Some(Shape::Struct { fields, .. })
                    if fields.iter().any(|(field, _)| field == "__exception__"))
                {
                    (reason.ty, reason.kind)
                } else {
                    return Err(self.reject(
                        "EXN-TYPE",
                        "native Kernel.Utils.raise/1 requires a binary, exception module or exception struct",
                        &reason.span,
                    ));
                }
            }
            Adapter::UnicodeConversionException => {
                let helper = FunctionId::new("ExNative.Native.UnicodeError", "exception", 1);
                return self.lower_call(helper, None, args.collect(), span);
            }
            Adapter::ErlangReraise => return self.reraise(args.collect(), span),
            Adapter::ErlangErrorArgs => {
                let reason = args.next().expect("resolved erlang.error reason");
                let arguments = args.next().expect("resolved erlang.error arguments");
                let unsupported = || {
                    self.reject(
                        "EXN-TYPE",
                        "erlang.error/2 requires a typed badmap reason and proper argument list",
                        span,
                    )
                };
                let badmap = matches!(&reason.kind, ExprKind::Tuple(pair)
                    if matches!(pair.first().map(|tag| &tag.kind), Some(ExprKind::Atom(name)) if name == "badmap"));
                if !badmap {
                    // The argument list only names the arguments of the top
                    // stack frame, so the error is erlang:error/1's. The
                    // arguments evaluate first here, which is unobservable
                    // only when they have no effects.
                    if !self.shapes.is_list_domain(arguments.ty) || !effect_free(&arguments) {
                        return Err(unsupported());
                    }
                    let (ty, raised) =
                        self.lower_adapter(Adapter::ErlangError, vec![reason], span)?;
                    let raised = TypedExpr {
                        id: format!("{}.raised", arguments.id),
                        span: span.clone(),
                        ty,
                        kind: raised,
                    };
                    return Ok((ty, ExprKind::Block(vec![arguments, raised])));
                }
                let ExprKind::Tuple(pair) = reason.kind else {
                    return Err(unsupported());
                };
                let Ok([tag, value]) = <Vec<TypedExpr> as TryInto<[TypedExpr; 2]>>::try_into(pair)
                else {
                    return Err(unsupported());
                };
                if !matches!(tag.kind, ExprKind::Atom(name) if name == "badmap")
                    || !self.shapes.is_list_domain(arguments.ty)
                {
                    return Err(unsupported());
                }
                (
                    Type::ATOM,
                    ExprKind::BadMap {
                        value: Box::new(value),
                        arguments: Box::new(arguments),
                    },
                )
            }
            Adapter::ErlangError => {
                let reason = args.next().expect("resolved error arity");
                if matches!(self.shapes.get(reason.ty), Some(Shape::Struct { module, fields, .. })
                    if module == "Elixir.ArgumentError" && fields.iter().any(|(field, ty)| field == "message" && ty.is_binary()))
                {
                    let message = TypedExpr {
                        id: format!("{}.message", reason.id),
                        span: reason.span.clone(),
                        ty: Type::Binary,
                        kind: ExprKind::Project {
                            value: Box::new(reason),
                            projection: Projection::StructField("message".into()),
                        },
                    };
                    self.record_capability(Capability::RAISE, "raise ArgumentError");
                    return Ok((
                        Type::ATOM,
                        ExprKind::Raise(
                            RaiseKind::Argument,
                            Box::new(message),
                            self.source_origin(),
                        ),
                    ));
                }
                // A finite choice can mix explicit exception structs and
                // raw Erlang terms. Inspect the module after projection.
                if matches!(self.shapes.get(reason.ty), Some(Shape::Union(_))) {
                    return self.dynamic_erlang_error(reason, span);
                }
                let reason = match self.exception_struct_raise(reason, span)? {
                    Ok(lowered) => return Ok(lowered),
                    Err(reason) => reason,
                };
                let unsupported = || {
                    self.reject(
                        "EXN-UNSUPPORTED",
                        "this erlang.error reason has no native lowering",
                        span,
                    )
                };
                // erlang:error(badarg) is the BIF argument error without error
                // information, which Elixir reports as "argument error".
                if matches!(&reason.kind, ExprKind::Atom(name) if name == "badarg") {
                    self.record_capability(Capability::ERLANG_ERROR, adapter.name());
                    return Ok((
                        Type::ATOM,
                        ExprKind::BifArgumentError {
                            details: BifArgumentDetails::Literal(String::new()),
                            origin: self.source_origin(),
                        },
                    ));
                }
                if reason.ty.is_atom()
                    && !self.reported_as_erlang_error(&reason)
                    && !matches!(&reason.kind, ExprKind::Atom(name) if name == "badarith")
                {
                    self.record_capability(Capability::ERLANG_ERROR, adapter.name());
                    return Ok((
                        Type::ATOM,
                        ExprKind::ErlangAtomRaise {
                            reason: Box::new(reason),
                            origin: RaiseOrigin::Call(self.stack_origin()),
                        },
                    ));
                }
                if let ExprKind::Tuple(fields) = &reason.kind
                    && let [tag, _] = fields.as_slice()
                    && matches!(&tag.kind, ExprKind::Atom(name) if name == "badmatch")
                {
                    let ExprKind::Tuple(fields) = reason.kind else {
                        unreachable!("matched a two-element badmatch reason");
                    };
                    let value = fields.into_iter().nth(1).expect("badmatch error term");
                    self.record_capability(Capability::ERLANG_ERROR, adapter.name());
                    return Ok(self.case_expression(
                        vec![value],
                        Vec::new(),
                        false,
                        MatchFailure::Assignment(Some(span.clone())),
                    ));
                }
                if let ExprKind::Tuple(items) = &reason.kind
                    && let [tag, _] = items.as_slice()
                    && let ExprKind::Atom(tag) = &tag.kind
                    && let Some(exception) = MatchException::explicit_error(tag)
                {
                    let ExprKind::Tuple(items) = reason.kind else {
                        unreachable!("matched an explicit error pair");
                    };
                    let value = items.into_iter().nth(1).expect("error term");
                    self.record_capability(Capability::ERLANG_ERROR, adapter.name());
                    return Ok((
                        Type::ATOM,
                        ExprKind::ErlangMatchRaise {
                            exception,
                            value: Box::new(value),
                            origin: self.source_origin().map(RaiseOrigin::Call),
                        },
                    ));
                }
                let bad_boolean = matches!(&reason.kind, ExprKind::Tuple(fields)
                    if fields.len() == 3 && matches!(&fields[0].kind, ExprKind::Atom(tag) if tag == "badbool"));
                if !bad_boolean {
                    if !self.reported_as_erlang_error(&reason)
                        && !matches!(&reason.kind, ExprKind::Atom(name) if name == "badarith")
                    {
                        return self.dynamic_erlang_error(reason, span);
                    }
                    self.record_capability(Capability::ERLANG_ERROR, adapter.name());
                    return Ok((
                        Type::ATOM,
                        ExprKind::ErlangRaise {
                            reason: Box::new(reason),
                            origin: self.source_origin().map(RaiseOrigin::Call),
                        },
                    ));
                }
                let ExprKind::Tuple(fields) = reason.kind else {
                    return Err(unsupported());
                };
                let Ok([tag, operation, value]): Result<[TypedExpr; 3], _> = fields.try_into()
                else {
                    return Err(unsupported());
                };
                if !matches!(tag.kind, ExprKind::Atom(tag) if tag == "badbool") {
                    return Err(unsupported());
                }
                if !operation.ty.is_atom() {
                    return Err(unsupported());
                }
                (
                    Type::ATOM,
                    ExprKind::BadBoolean {
                        operation: Box::new(operation),
                        value: Box::new(value),
                        origin: self.source_origin().map(RaiseOrigin::Call),
                    },
                )
            }
            Adapter::Transfer(kind) => {
                let value = args.next().expect("resolved transfer arity");
                if self.shapes.contains_foreign_handle(value.ty) {
                    return Err(self.reject(
                        "EXN-FFI",
                        "a borrowed C handle cannot leave its scope through a throw or exit",
                        &value.span,
                    ));
                }
                if kind == TransferKind::Exit && self.target == Target::Actor {
                    self.require_sendable(&value)?;
                    self.observed_exits.insert(value.ty);
                }
                let origin = if self.target == Target::Actor
                    || kind == TransferKind::Throw
                    || self.caught_stack_layout.is_some()
                {
                    self.source_origin()
                } else {
                    None
                };
                (
                    Type::ATOM,
                    ExprKind::Transfer(kind, Box::new(value), origin.map(RaiseOrigin::Call)),
                )
            }
            Adapter::Argv => (Type::BinaryList, ExprKind::Argv),
            Adapter::ApplicationStart { call, erlang, .. } => {
                return self.start_application(args.collect(), call, erlang, adapter.name(), span);
            }
            Adapter::ApplicationStop { .. } => {
                return self.stop_application(
                    args.next().expect("resolved application stop arity"),
                    adapter.name(),
                );
            }
            Adapter::ApplicationEnv(op) => {
                return self.lower_application_env(op, args.collect(), span);
            }
            Adapter::ApplicationMetadata(query) => {
                return self.application_metadata(query, args.collect(), span);
            }
            Adapter::LoggerPrimary(op) => {
                return self.lower_logger_primary(op, args.collect(), span);
            }
            Adapter::CaughtStackPrefix => {
                return self.lower_caught_stack_prefix(args.collect(), span);
            }
            Adapter::PersistentTerm(op) => {
                return self.lower_persistent_term(op, args.collect(), span);
            }
            Adapter::Dictionary(op) => {
                return self.lower_dictionary(op, args.collect(), span);
            }
            Adapter::Random(operation) => {
                if operation == RandomOp::Uniform {
                    self.record_capability(Capability::FLOAT_ARITHMETIC, adapter.name());
                    return Ok((Type::Float, ExprKind::RandomUniform));
                }
                let algorithm = if operation == RandomOp::Seed {
                    let choice = args.next().expect("resolved RNG algorithm");
                    let algorithm =
                        match &choice.kind {
                            ExprKind::Atom(name) if name == "exs64" => RandomAlgorithm::Exs64,
                            ExprKind::Atom(name) if name == "exsss" => RandomAlgorithm::Exsss,
                            _ => return Err(self.reject(
                                "EXN-UNSUPPORTED",
                                "native rand.seed/2 supports literal :exs64 and :exsss algorithms",
                                &choice.span,
                            )),
                        };
                    Some(algorithm)
                } else {
                    None
                };
                let input = args.next().expect("resolved random input");
                match operation {
                    RandomOp::LegacySeed | RandomOp::Seed => {
                        if !matches!(self.shapes.get(input.ty), Some(Shape::Tuple(fields)) if fields.len() == 3 && fields.iter().all(|ty| ty.is_integer()))
                        {
                            return Err(self.reject(
                                "EXN-TYPE",
                                "native random seeds require a three-integer tuple",
                                &input.span,
                            ));
                        }
                        if let Some(algorithm) = algorithm {
                            (Type::ATOM, ExprKind::SeedRandom(algorithm, Box::new(input)))
                        } else {
                            let previous = input.ty;
                            let ty = self.shapes.union([Type::ATOM, previous]);
                            (ty, ExprKind::LegacyRandomSeed(Box::new(input), previous))
                        }
                    }
                    RandomOp::LegacyUniform => {
                        self.require_integer(adapter, &input)?;
                        self.record_capability(Capability::LEGACY_RANDOM_UNIFORM, adapter.name());
                        self.record_capability(Capability::FLOAT_ARITHMETIC, adapter.name());
                        (
                            Type::Integer,
                            ExprKind::LegacyRandomUniform(Box::new(input)),
                        )
                    }
                    RandomOp::Bounded => {
                        self.require_integer(adapter, &input)?;
                        self.record_capability(Capability::BOUNDED_RANDOM_UNIFORM, adapter.name());
                        self.record_capability(Capability::FLOAT_ARITHMETIC, adapter.name());
                        (Type::Integer, ExprKind::BoundedRandom(Box::new(input)))
                    }
                    RandomOp::Uniform => unreachable!("uniform/0 has no input"),
                    RandomOp::Shuffle => {
                        if !self.shapes.is_list_domain(input.ty) {
                            return Err(self.reject(
                                "EXN-TYPE",
                                "native Enum.shuffle/1 requires a typed proper list",
                                &input.span,
                            ));
                        }
                        let items: Vec<_> = self
                            .shapes
                            .alternatives(&input.ty)
                            .iter()
                            .filter_map(|&ty| self.shapes.list_element(ty).flatten())
                            .collect();
                        let element = (!items.is_empty()).then(|| self.shapes.union(items));
                        (
                            self.shapes.list(element),
                            ExprKind::Shuffle(Box::new(input)),
                        )
                    }
                }
            }
            Adapter::ForeignCall => {
                let prototype = args.next().expect("resolved C declaration");
                let arguments = args.next().expect("resolved C arguments");
                self.foreign_call(prototype, arguments, false, None)?
            }
            Adapter::ForeignSharedCall => {
                let library = args.next().expect("resolved C library path");
                if !library.ty.is_binary() {
                    return Err(self.reject(
                        "EXN-FFI",
                        "a C shared library path must be a binary",
                        &library.span,
                    ));
                }
                let prototype = args.next().expect("resolved C function declaration");
                let arguments = args.next().expect("resolved C argument list");
                self.foreign_call(prototype, arguments, false, Some(library))?
            }
            Adapter::ForeignWithHandle => {
                if self.target != Target::Native {
                    return Err(self.reject(
                        "EXN-FFI",
                        "scoped C handles require the native target",
                        span,
                    ));
                }
                let acquire = args.next().expect("resolved C acquisition declaration");
                let arguments = args.next().expect("resolved C acquisition arguments");
                let release = args.next().expect("resolved C release declaration");
                let callback = args.next().expect("resolved C callback");
                self.foreign_scope(acquire, arguments, release, callback, span)?
            }
            Adapter::EtfServe(payload) => {
                let atoms = if payload == EtfPayload::Atom {
                    let domain = args.next().expect("resolved ETF atom domain");
                    self.etf_atoms(&domain)?
                } else {
                    Vec::new()
                };
                let (schema, input_type) = if let Some(ty) = payload.scalar_type() {
                    (None, ty)
                } else {
                    let schema = args.next().expect("resolved ETF input schema");
                    let (schema, ty) = self.etf_schema(&schema)?;
                    (Some(schema), ty)
                };
                let callback = args.next().expect("resolved ETF worker arity");
                let captured = TypedExpr {
                    id: format!("{}.worker", callback.id),
                    span: callback.span.clone(),
                    ty: callback.ty,
                    kind: ExprKind::EtfCallback,
                };
                let input = TypedExpr {
                    id: format!("{}.input", callback.id),
                    span: span.clone(),
                    ty: input_type,
                    kind: ExprKind::EtfInput(payload),
                };
                let (ty, kind) = self.invoke_values(&callback.id, span, captured, vec![input])?;
                let body = TypedExpr {
                    id: format!("{}.reply", callback.id),
                    span: span.clone(),
                    ty,
                    kind,
                };
                let supports_output = payload.scalar_type().map_or_else(
                    || self.etf_output_type(ty),
                    |expected| self.shapes.same_repr(ty, expected),
                );
                if !supports_output && !body.diverges() {
                    let requirement = match payload {
                        EtfPayload::Int64 | EtfPayload::Integer => "an integer",
                        EtfPayload::Binary => "a binary",
                        EtfPayload::Atom => "an atom",
                        EtfPayload::Term => "a typed ETF term",
                    };
                    return Err(self.reject(
                        "EXN-ETF",
                        format!("the ETF worker handler must return {requirement}"),
                        &callback.span,
                    ));
                }
                (
                    Type::ATOM,
                    ExprKind::EtfServe {
                        callback: Box::new(callback),
                        body: Box::new(body),
                        payload,
                        atoms,
                        schema,
                    },
                )
            }
            Adapter::ActorSelf => (self.shapes.actor_pid(), ExprKind::ActorSelf),
            Adapter::ActorYield => (self.shapes.atom("true"), ExprKind::ActorYield),
            Adapter::TlsProviderReady => {
                let source = &self.stack.last().expect("lowering TLS startup").source;
                if source.module != "ssl_manager" || !self.definitions[source].native_helper {
                    return Err(self.reject(
                        "EXN-CALL",
                        "TLS provider initialization is private to the native SSL manager",
                        span,
                    ));
                }
                (Type::ATOM, ExprKind::TlsProviderReady)
            }
            Adapter::ActorGroupLeader { kernel } => {
                if kernel {
                    self.record_capability(Capability::KERNEL_GROUP_LEADER, adapter.name());
                }
                self.record_capability(Capability::PROCESS_GROUP_LEADER, adapter.name());
                (
                    self.shapes.actor_pid(),
                    ExprKind::ActorGroupLeader { kernel },
                )
            }
            Adapter::IoScanDispatch => {
                return self.dispatch_scan(args.collect(), span);
            }
            Adapter::IoScanCallback => {
                let request = args.next().expect("resolved scan request");
                let continuation = args.next().expect("resolved scan continuation");
                let input = args.next().expect("resolved scan input");
                return self.call_scan_callback(request, continuation, input, span);
            }
            Adapter::IoInputDevice => {
                let value = args.next().expect("resolved input device");
                if self.target != Target::Actor {
                    return Ok((value.ty, value.kind));
                }
                self.record_capability(Capability::PROCESS_GROUP_LEADER, adapter.name());
                let pid = self.shapes.actor_pid();
                (
                    self.shapes.union([Type::ATOM, pid]),
                    ExprKind::ActorIoInputDevice {
                        value: Box::new(value),
                        pid,
                    },
                )
            }
            Adapter::ActorSetGroupLeader { elixir } => {
                self.record_capability(Capability::PROCESS_GROUP_LEADER, adapter.name());
                (
                    Type::ATOM,
                    ExprKind::ActorSetGroupLeader {
                        first: Box::new(args.next().expect("first group leader argument")),
                        second: Box::new(args.next().expect("second group leader argument")),
                        elixir,
                        pid: self.shapes.actor_pid(),
                    },
                )
            }
            // Every process and reference belongs to the one local node,
            // named as a BEAM node that is not distributed names itself.
            Adapter::Node { argument } => {
                let local = ExprKind::Atom(LOCAL_NODE.into());
                let node_type = self.shapes.atom(LOCAL_NODE);
                if !argument {
                    return Ok((node_type, local));
                }
                let value = args.next().expect("resolved erlang.node arity");
                if !matches!(
                    self.shapes.get(value.ty),
                    Some(Shape::ActorPid | Shape::ActorReference)
                ) {
                    return Err(self.reject(
                        "EXN-TYPE",
                        "erlang.node/1 requires a local PID or reference",
                        &value.span,
                    ));
                }
                // Named after its argument, as other nodes the analysis
                // adds are after theirs; a span's file would put the
                // frontend's path in the program's source map.
                let node = TypedExpr {
                    id: format!("{}.node", value.id),
                    span: span.clone(),
                    ty: node_type,
                    kind: local,
                };
                (node_type, ExprKind::Block(vec![value, node]))
            }
            Adapter::SupervisorStart { otp, three } => {
                let name = (otp && three).then(|| args.next().expect("registered supervisor name"));
                let first = args.next().expect("supervisor module or children");
                let second = args.next().expect("supervisor argument or options");
                if otp || three || first.ty.is_atom() {
                    return self.in_child_process(|child| {
                        child.module_supervisor_start(
                            first,
                            second,
                            args.next(),
                            name,
                            adapter.name(),
                            span,
                        )
                    });
                }
                return self.in_child_process(|child| child.supervisor_start(first, second));
            }
            Adapter::GenServer(op) => return op.lower(self, args, span),
            Adapter::ActorMakeRef => (self.shapes.actor_reference(), ExprKind::ActorMakeRef),
            Adapter::ActorIdentityText(kind) => {
                let value = args.next().expect("resolved actor identity text argument");
                if kind == ActorIdentityKind::Reference
                    && self.shapes.alternatives(&value.ty).iter().any(|&member| {
                        matches!(self.shapes.get(member), Some(Shape::BinaryPatternReference))
                    })
                {
                    return Err(self.reject(
                        "EXN-TYPE",
                        "erlang.ref_to_list/1 cannot print the identity of a compiled binary pattern",
                        &value.span,
                    ));
                }
                self.record_capability(Capability::TYPED_LIST, adapter.name());
                (
                    self.shapes.list(Some(Type::Integer)),
                    ExprKind::ActorIdentityText(kind, Box::new(value)),
                )
            }
            Adapter::ActorAlias { options } => {
                self.record_capability(Capability::PROCESS_ALIASES, adapter.name());
                let options =
                    options.then(|| Box::new(args.next().expect("resolved alias options")));
                (self.shapes.actor_reference(), ExprKind::ActorAlias(options))
            }
            Adapter::ActorUnalias => {
                self.record_capability(Capability::PROCESS_ALIASES, adapter.name());
                let reference = Box::new(args.next().expect("resolved unalias reference"));
                (Type::ATOM, ExprKind::ActorUnalias { reference })
            }
            Adapter::ActorList { names, .. } => {
                let element = if names {
                    Type::ATOM
                } else {
                    self.shapes.actor_pid()
                };
                self.record_capability(Capability::TYPED_LIST, adapter.name());
                (
                    self.shapes.list(Some(element)),
                    ExprKind::ActorList { names },
                )
            }
            Adapter::ActorAlive => {
                let pid = args.next().expect("resolved process liveness arity");
                if !matches!(self.shapes.get(pid.ty), Some(Shape::ActorPid)) {
                    return Err(self.reject(
                        "EXN-TYPE",
                        "Process.alive?/1 requires a local PID",
                        &pid.span,
                    ));
                }
                (Type::ATOM, ExprKind::ActorAlive(Box::new(pid)))
            }
            Adapter::ActorRegister { direct } => {
                let first = args.next().expect("first process registration argument");
                let second = args.next().expect("second process registration argument");
                let (pid, name) = if direct {
                    (second, first)
                } else {
                    (first, second)
                };
                if !direct {
                    if !matches!(self.shapes.get(pid.ty), Some(Shape::ActorPid)) {
                        return Err(self.reject(
                            "EXN-TYPE",
                            "Process.register/2 requires a local PID",
                            &pid.span,
                        ));
                    }
                    self.require_process_name(&name)?;
                }
                (
                    Type::ATOM,
                    ExprKind::ActorRegister {
                        pid: Box::new(pid),
                        name: Box::new(name),
                        direct,
                    },
                )
            }
            Adapter::ActorUnregister => {
                let name = args.next().expect("resolved process name arity");
                (Type::ATOM, ExprKind::ActorUnregister(Box::new(name)))
            }
            Adapter::ActorWhereis { direct } => {
                let name = args.next().expect("resolved process name arity");
                if !direct {
                    self.require_process_name(&name)?;
                } else if !self
                    .shapes
                    .alternatives(&name.ty)
                    .iter()
                    .any(|member| member.is_atom())
                {
                    let error = TypedExpr {
                        id: format!("{}.whereis_failure", name.id),
                        span: name.span.clone(),
                        ty: Type::ATOM,
                        kind: ExprKind::BifArgumentError {
                            details: BifArgumentDetails::Literal(
                                "  * 1st argument: not an atom\n".into(),
                            ),
                            origin: self.source_origin(),
                        },
                    };
                    return Ok((Type::ATOM, ExprKind::Block(vec![name, error])));
                }
                let pid = self.shapes.actor_pid();
                let result = self.shapes.union([Type::ATOM, pid]);
                (
                    result,
                    ExprKind::ActorWhereis {
                        name: Box::new(name),
                        pid,
                        direct,
                    },
                )
            }
            Adapter::ActorMonitor { direct, options } => {
                if direct {
                    let kind = args.next().expect("resolved monitor kind");
                    if !matches!(&kind.kind, ExprKind::Atom(value) if value == "process") {
                        return Err(self.reject(
                            "EXN-ACTOR-UNSUPPORTED",
                            "monitor kind must be :process",
                            &kind.span,
                        ));
                    }
                }
                let target = args.next().expect("resolved monitor target");
                let targets = self.shapes.alternatives(&target.ty).to_vec();
                let registered = |ty: Type| {
                    ty.is_atom()
                        || matches!(self.shapes.get(ty), Some(Shape::Tuple(parts)) if matches!(parts.as_slice(), [name, host] if name.is_atom() && host.is_atom()))
                };
                if !targets.iter().all(|&target| {
                    registered(target) || matches!(self.shapes.get(target), Some(Shape::ActorPid))
                }) {
                    return Err(self.reject(
                        "EXN-TYPE",
                        "monitor requires a local PID or registered name",
                        &target.span,
                    ));
                }
                let named_subject = targets
                    .iter()
                    .any(|member| registered(*member))
                    .then(|| self.shapes.tuple(vec![Type::ATOM, Type::ATOM]));
                let objects = targets.into_iter().map(|target| {
                    if target.is_atom() {
                        named_subject.expect("registered name tuple")
                    } else {
                        target
                    }
                });
                let object = self.shapes.union(objects);
                let reference = self.shapes.actor_reference();
                let options = options.then(|| Box::new(args.next().expect("monitor options")));
                if options.is_some() || named_subject.is_some() {
                    self.record_capability(Capability::PROCESS_ALIASES, adapter.name());
                }
                let message = if let Some(options) = &options {
                    let tag = self.monitor_tag_type(options.ty);
                    self.observe_tagged_monitor_message(object, reference, tag)
                } else {
                    self.observe_monitor_message(object, reference)
                };
                (
                    reference,
                    ExprKind::ActorMonitor {
                        target: Box::new(target),
                        options,
                        named_subject,
                        message,
                    },
                )
            }
            Adapter::ActorDemonitor { options } => {
                let reference = args.next().expect("resolved demonitor reference");
                let mut flush = false;
                let mut info = false;
                if options {
                    let options = args.next().expect("resolved demonitor options");
                    let unsupported = || {
                        self.reject(
                            "EXN-ACTOR-UNSUPPORTED",
                            "demonitor options require a literal list of :flush and :info",
                            &options.span,
                        )
                    };
                    let ExprKind::List { items, tail: None } = &options.kind else {
                        return Err(unsupported());
                    };
                    for item in items {
                        match &item.kind {
                            ExprKind::Atom(name) if name == "flush" => flush = true,
                            ExprKind::Atom(name) if name == "info" => info = true,
                            _ => return Err(unsupported()),
                        }
                    }
                }
                (
                    Type::ATOM,
                    ExprKind::ActorDemonitor {
                        reference: Box::new(reference),
                        flush,
                        info,
                    },
                )
            }
            Adapter::ActorTimer(operation) => {
                let args = args.collect::<Vec<_>>();
                let reference = self.shapes.actor_reference();
                self.record_capability(Capability::PROCESS_TIMERS, operation.name());
                let (result, message) = match operation {
                    TimerOperation::Create { wrapped, .. } => {
                        self.record_capability(Capability::TIME, operation.name());
                        self.require_sendable(&args[2])?;
                        let message = if wrapped {
                            self.shapes.tuple(vec![Type::ATOM, reference, args[2].ty])
                        } else {
                            args[2].ty
                        };
                        (reference, Some(message))
                    }
                    TimerOperation::Query { options, .. } => {
                        let result = self.shapes.union([Type::ATOM, Type::Integer]);
                        let message = options.then(|| {
                            let mut references = self
                                .shapes
                                .alternatives(&args[0].ty)
                                .iter()
                                .copied()
                                .filter(|&ty| self.shapes.is_reference(ty))
                                .collect::<Vec<_>>();
                            if references.is_empty() {
                                references.push(reference);
                            }
                            let reference = self.shapes.union(references);
                            self.shapes.tuple(vec![Type::ATOM, reference, result])
                        });
                        (result, message)
                    }
                };
                if let Some(message) = message {
                    self.observed_messages.insert((message, None));
                }
                (
                    result,
                    ExprKind::ActorTimer(TimerCall {
                        operation,
                        args,
                        result,
                        message,
                    }),
                )
            }
            Adapter::ActorLink { unlink } => {
                let pid = args.next().expect("resolved link PID");
                self.require_local_pid(&pid)?;
                let message = (!unlink).then(|| self.observe_exit_message(pid.ty));
                (
                    Type::ATOM,
                    ExprKind::ActorLink {
                        pid: Box::new(pid),
                        message,
                    },
                )
            }
            Adapter::ActorHibernate => {
                self.record_capability(Capability::ACTOR_HIBERNATE, adapter.name());
                self.actor_entry(args, span, None)?
            }
            Adapter::ActorSaveCalls => {
                self.record_capability(Capability::ACTOR_SAVED_CALLS, adapter.name());
                (
                    Type::Integer,
                    ExprKind::ActorSaveCalls(Box::new(std::array::from_fn(|_| {
                        args.next().expect("process flag argument")
                    }))),
                )
            }
            Adapter::ActorTrapExit => {
                let flag = args.next().expect("resolved process flag");
                if !matches!(&flag.kind, ExprKind::Atom(name) if name == "trap_exit") {
                    return Err(self.reject(
                        "EXN-ACTOR-UNSUPPORTED",
                        "process flag must be :trap_exit",
                        &flag.span,
                    ));
                }
                let value = args.next().expect("resolved trap_exit value");
                if !value.ty.is_atom() {
                    return Err(self.reject(
                        "EXN-TYPE",
                        "trap_exit requires a boolean",
                        &value.span,
                    ));
                }
                (Type::ATOM, ExprKind::ActorTrapExit(Box::new(value)))
            }
            Adapter::ActorExitSignal => {
                let pid = args.next().expect("resolved exit target");
                let reason = args.next().expect("resolved exit reason");
                self.require_local_pid(&pid)?;
                self.require_sendable(&reason)?;
                self.observed_exits.insert(reason.ty);
                let message = self.observe_exit_message(pid.ty);
                (
                    Type::ATOM,
                    ExprKind::ActorExitSignal {
                        pid: Box::new(pid),
                        reason: Box::new(reason),
                        message,
                    },
                )
            }
            Adapter::ActorInfo { elixir, defaults } => {
                let pid = args.next().expect("resolved process info PID");
                let item = args.next();
                debug_assert_eq!(defaults, item.is_none());
                self.record_capability(Capability::ACTOR_PROCESS_INFO, adapter.name());
                self.process_information(pid, item, elixir)?
            }
            Adapter::ActorSpawn {
                mode,
                mfa: false,
                options,
            } => {
                let callback = args.next().expect("resolved spawn arity");
                self.spawn_actor_callback(
                    callback,
                    mode,
                    options.then(|| (args.next().unwrap(), 2)),
                    span,
                )?
            }
            Adapter::ActorSpawn {
                mode,
                mfa: true,
                options,
            } => self.actor_entry(args, span, Some((mode, options)))?,
            Adapter::ActorSend { options } => {
                let pid = args.next().expect("resolved send destination");
                let value = args.next().expect("resolved send message");
                if !options
                    && !self.shapes.alternatives(&pid.ty).iter().all(|&ty| {
                        ty.is_atom()
                            || matches!(self.shapes.get(ty), Some(Shape::ActorPid))
                            || self.shapes.is_reference(ty)
                    })
                {
                    return Err(self.reject(
                        "EXN-TYPE",
                        "send destination must be a local actor PID, registered name, or alias reference",
                        &pid.span,
                    ));
                }
                if self
                    .shapes
                    .alternatives(&pid.ty)
                    .iter()
                    .any(|&ty| matches!(self.shapes.get(ty), Some(Shape::ActorReference)))
                {
                    self.record_capability(Capability::PROCESS_ALIASES, adapter.name());
                }
                self.require_sendable(&value)?;
                self.observe_server_packet(&value);
                self.observed_messages
                    .insert((value.ty, value.first_tuple_atom().map(str::to_owned)));
                let options =
                    options.then(|| Box::new(args.next().expect("resolved send options")));
                (
                    if options.is_some() {
                        Type::ATOM
                    } else {
                        value.ty
                    },
                    ExprKind::ActorSend {
                        pid: Box::new(pid),
                        value: Box::new(value),
                        options,
                    },
                )
            }
            Adapter::ParseIntegerPrefix { .. } => {
                let value = args.next().expect("resolved Integer.parse text");
                let radix = args.next().map(Box::new);
                self.record_capability(Capability::INTEGER_PREFIX, adapter.name());
                if let Some(base) = &radix {
                    if !self.shapes.is_scalar(base.ty) {
                        return Err(self.reject(
                            "EXN-TYPE",
                            "Integer.parse/2 requires a supported scalar base",
                            &base.span,
                        ));
                    }
                    self.record_capability(Capability::SCALAR_INSPECTION, adapter.name());
                    if self
                        .shapes
                        .alternatives(&base.ty)
                        .iter()
                        .any(|ty| ty.is_float())
                    {
                        self.record_capability(Capability::FLOAT_FORMATTING, adapter.name());
                    }
                }
                let parsed = self.shapes.tuple(vec![Type::Integer, Type::Binary]);
                (
                    self.shapes.union([Type::ATOM, parsed]),
                    ExprKind::IntegerPrefix {
                        value: Box::new(value),
                        radix,
                        parsed,
                    },
                )
            }
            Adapter::RegexVersion { elixir } => {
                let result = if elixir {
                    self.shapes.tuple(vec![Type::Binary, Type::ATOM])
                } else {
                    Type::Binary
                };
                (result, ExprKind::RegexVersion { elixir })
            }
            Adapter::SystemInfo(query) => self.system_information(query, args.next())?,
            Adapter::LocalNodes(false) => (
                self.shapes.list(None),
                ExprKind::List {
                    items: Vec::new(),
                    tail: None,
                },
            ),
            Adapter::LocalNodes(true) => {
                self.record_capability(Capability::TYPED_LIST, adapter.name());
                self.record_capability(Capability::ERLANG_ERROR, adapter.name());
                let selector = args.next().expect("resolved node selector arity");
                (
                    self.shapes.list(Some(Type::ATOM)),
                    ExprKind::LocalNodes(Box::new(selector)),
                )
            }
            Adapter::NodeAlive => (self.shapes.atom("false"), ExprKind::Atom("false".into())),
            Adapter::RegistryLockIdentity => {
                let key = args.next().expect("registry lock key");
                if !self.shapes.is_portable_hash_term(key.ty) {
                    return Err(self.reject(
                        "EXN-REGISTRY-UNSUPPORTED",
                        "registry lock keys need a supported data layout",
                        &key.span,
                    ));
                }
                (Type::Binary, ExprKind::RegistryLockIdentity(Box::new(key)))
            }
            Adapter::PortableTermHash(explicit_range) => {
                let term = args.next().expect("phash2 term");
                if !self.shapes.is_portable_hash_term(term.ty) {
                    return Err(self.reject(
                        "EXN-TERM-HASH-UNSUPPORTED",
                        "portable term hashing needs a supported data layout",
                        &term.span,
                    ));
                }
                (
                    Type::Integer,
                    ExprKind::PortableTermHash {
                        term: Box::new(term),
                        range: explicit_range.then(|| Box::new(args.next().expect("phash2 range"))),
                    },
                )
            }
            Adapter::UniqueInteger(options) => (
                Type::Integer,
                ExprKind::UniqueInteger(options.then(|| Box::new(args.next().unwrap()))),
            ),
            Adapter::ClockTime { clock, unit } => {
                return Ok(self.clock_time(
                    adapter,
                    clock,
                    unit.then(|| args.next().expect("resolved clock unit arity")),
                ));
            }
            Adapter::SystemTime(operation) => {
                return self.lower_system_time(operation, args.collect(), span);
            }
            Adapter::DeprecatedTimeUnit => {
                return self.deprecated_time_unit(adapter, args.collect(), span);
            }
            Adapter::ConvertTimeUnit => {
                return Ok(self.convert_time_unit(adapter, args.collect()));
            }
            Adapter::FormatIntegerCharlist | Adapter::FormatIntegerCharlistRadix => {
                let value = args.next().expect("resolved integer_to_list arity");
                let radix = args.next().map(Box::new);
                // The charlist conversion is the runtime's UTF-8 decoder.
                self.record_capability(Capability::UTF8_CHARDATA, adapter.name());
                // The digits are ASCII, so the charlist of the formatted
                // binary is integer_to_list's, with integer_to_binary's
                // argument errors, which name the same arguments.
                let digits = TypedExpr {
                    id: format!("{}.digits", value.id),
                    span: span.clone(),
                    ty: Type::Binary,
                    kind: ExprKind::IntegerRadix {
                        operation: RadixOp::FormatChars,
                        value: Box::new(value),
                        radix,
                    },
                };
                (
                    self.shapes.list(Some(Type::Integer)),
                    ExprKind::StringToCharlist(Box::new(digits)),
                )
            }
            Adapter::ParseInteger
            | Adapter::ParseIntegerRadix
            | Adapter::FormatInteger
            | Adapter::FormatIntegerRadix => {
                let value = args.next().expect("resolved radix conversion arity");
                let (operation, result) = match adapter {
                    Adapter::ParseInteger | Adapter::ParseIntegerRadix => {
                        if !self
                            .shapes
                            .alternatives(&value.ty)
                            .iter()
                            .any(|ty| ty.is_binary())
                        {
                            return Err(self.reject(
                                "EXN-TYPE",
                                format!("{} requires a binary", adapter.name()),
                                &value.span,
                            ));
                        }
                        (RadixOp::Parse, Type::Integer)
                    }
                    _ => (RadixOp::Format, Type::Binary),
                };
                let radix = args.next().map(Box::new);
                if operation == RadixOp::Parse
                    && let Some(radix) = &radix
                {
                    self.require_integer(adapter, radix)?;
                }
                (
                    result,
                    ExprKind::IntegerRadix {
                        operation,
                        value: Box::new(value),
                        radix,
                    },
                )
            }
            Adapter::ParseIntegerChars { .. } => {
                let value = args.next().expect("resolved integer charlist argument");
                if !self.shapes.is_list_domain(value.ty) {
                    return Err(self.reject(
                        "EXN-TYPE",
                        format!("{} requires a typed proper list", adapter.name()),
                        &value.span,
                    ));
                }
                let radix = args.next().map(Box::new);
                if let Some(radix) = &radix {
                    self.require_integer(adapter, radix)?;
                }
                (
                    Type::Integer,
                    ExprKind::IntegerRadix {
                        operation: RadixOp::ParseChars,
                        value: Box::new(value),
                        radix,
                    },
                )
            }
            Adapter::StrictFloat(operation) => {
                let value = args.next().expect("resolved float conversion argument");
                (
                    Type::Float,
                    ExprKind::StrictFloat(operation, Box::new(value)),
                )
            }
            Adapter::ParseAtomChars { existing } => {
                let value = args.next().expect("resolved atom charlist argument");
                if !self.shapes.is_list_domain(value.ty) {
                    return Err(self.reject(
                        "EXN-TYPE",
                        format!("{} requires a typed proper list", adapter.name()),
                        &value.span,
                    ));
                }
                self.record_capability(Capability::UNICODE_ATOM, adapter.name());
                (
                    Type::ATOM,
                    ExprKind::ListAtomParse {
                        value: Box::new(value),
                        existing,
                    },
                )
            }
            Adapter::BinaryAtom(operation) => {
                let value = args.next().expect("resolved atom binary argument");
                let encoding = args.next().map(Box::new);
                self.record_capability(Capability::UNICODE_ATOM, operation.name());
                (
                    Type::ATOM,
                    ExprKind::BinaryAtom(BinaryAtomCall {
                        operation,
                        value: Box::new(value),
                        encoding,
                    }),
                )
            }
            Adapter::Join { .. } | Adapter::IodataToBinary => {
                let items = args.next().expect("resolved binary assembly input");
                if adapter == Adapter::IodataToBinary {
                    if items.ty.is_binary() {
                        return Ok((Type::Binary, items.kind));
                    }
                    if !matches!(
                        self.list_domain(items.ty),
                        Some((_, None | Some(Type::Binary)))
                    ) {
                        return Ok(self.iodata(items, IodataOperation::Flatten));
                    }
                }
                let separator = args.next().unwrap_or_else(|| TypedExpr {
                    id: format!("{}.separator", items.id),
                    span: span.clone(),
                    ty: Type::Binary,
                    kind: ExprKind::Binary(Vec::new()),
                });
                let Some((domain, element)) = self.list_domain(items.ty) else {
                    return Err(self.reject(
                        "EXN-TYPE",
                        format!("{} requires a typed proper list", adapter.name()),
                        &items.span,
                    ));
                };
                if !separator.ty.is_binary() {
                    return Err(self.reject(
                        "EXN-TYPE",
                        format!("{} requires a binary separator", adapter.name()),
                        &separator.span,
                    ));
                }
                let conversion = if let Some(element) = element.filter(|ty| !ty.is_binary()) {
                    let id = format!("{}.join-item", items.id);
                    let (ty, kind) = self.string_chars(TypedExpr {
                        id: id.clone(),
                        span: items.span.clone(),
                        ty: element,
                        kind: ExprKind::ForItem {
                            bit_frame: false,
                            preserve: false,
                        },
                    })?;
                    Some((
                        domain,
                        Box::new(TypedExpr {
                            id,
                            span: items.span.clone(),
                            ty,
                            kind,
                        }),
                    ))
                } else {
                    None
                };
                (
                    Type::Binary,
                    ExprKind::Join {
                        items: Box::new(items),
                        separator: Box::new(separator),
                        conversion,
                    },
                )
            }
            Adapter::IodataLength => self.iodata(
                args.next().expect("resolved iolist size arity"),
                IodataOperation::Length,
            ),
            Adapter::ListToBinary => self.iodata(
                args.next().expect("resolved iolist conversion arity"),
                IodataOperation::ListToBinary,
            ),
            Adapter::RangeNew { step } => {
                let first = args.next().expect("resolved Range.new arity");
                let last = args.next().expect("resolved Range.new arity");
                let step = if step {
                    Some(Box::new(args.next().expect("resolved Range.new step")))
                } else {
                    self.require_integer(adapter, &first)?;
                    self.require_integer(adapter, &last)?;
                    None
                };
                let declared = ["first", "last", "step"].map(str::to_owned);
                let fields = declared
                    .iter()
                    .map(|name| (name.clone(), Type::Integer))
                    .collect();
                (
                    self.shapes
                        .struct_type("Elixir.Range".into(), fields, &declared),
                    ExprKind::RangeNew {
                        first: Box::new(first),
                        last: Box::new(last),
                        step,
                    },
                )
            }
            Adapter::IntegerUnary(operation) => {
                let argument = args.next().expect("resolved unary arity");
                self.require_integer(adapter, &argument)?;
                (
                    Type::Integer,
                    ExprKind::IntegerUnary(operation, Box::new(argument)),
                )
            }
            Adapter::IntegerBinary(operation) => {
                let left = args.next().expect("resolved binary arity");
                let right = args.next().expect("resolved binary arity");
                if !matches!(operation, BinaryOp::FloorDivide | BinaryOp::CeilDivide) {
                    self.require_integer(adapter, &left)?;
                    self.require_integer(adapter, &right)?;
                }
                (
                    Type::Integer,
                    ExprKind::IntegerBinary(operation, Box::new(left), Box::new(right)),
                )
            }
            Adapter::FloatUnary(operation) => {
                let argument = args.next().expect("resolved float unary arity");
                (
                    Type::Float,
                    ExprKind::FloatUnary(operation, Box::new(argument)),
                )
            }
            Adapter::FloatBinary(operation) => {
                let left = args.next().expect("resolved float binary arity");
                let right = args.next().expect("resolved float binary arity");
                for argument in [&left, &right] {
                    if !matches!(argument.ty, Type::Integer | Type::Float) {
                        return Err(self.reject(
                            "EXN-TYPE",
                            format!("{} requires a number for this argument", adapter.name()),
                            &argument.span,
                        ));
                    }
                }
                (
                    Type::Float,
                    ExprKind::FloatBinary(operation, Box::new(left), Box::new(right)),
                )
            }
            Adapter::Compare(operation) => {
                let left = args.next().expect("resolved comparison arity");
                let right = args.next().expect("resolved comparison arity");
                if operation.equality()
                    && let Some(equal) = self.literal_external_equality(&left, &right)
                {
                    let result = (equal != operation.negated()).to_string();
                    return Ok((self.shapes.atom(&result), ExprKind::Atom(result)));
                }
                if !operation.equality() {
                    for operand in [&left, &right] {
                        if !self.shapes.is_orderable(operand.ty) {
                            return Err(self.reject(
                                "EXN-TYPE",
                                "ordered comparison operands currently require numbers, atoms, bitstrings, tuples, proper lists, maps, structs, pids, or unions of them",
                                &operand.span,
                            ));
                        }
                    }
                }
                (
                    Type::ATOM,
                    ExprKind::Compare(operation, Box::new(left), Box::new(right)),
                )
            }
            Adapter::Extremum { max } => {
                let left = args.next().expect("resolved extremum left operand");
                let right = args.next().expect("resolved extremum right operand");
                self.require_scalar_domain(left.ty, "extremum operands", &left.span)?;
                self.require_scalar_domain(right.ty, "extremum operands", &right.span)?;
                let op = if max {
                    Comparison::GreaterEqual
                } else {
                    Comparison::LessEqual
                };
                (
                    self.shapes.union([left.ty, right.ty]),
                    ExprKind::Extremum(op, Box::new(left), Box::new(right)),
                )
            }
            Adapter::TypePredicate(predicate) => {
                let value = args.next().expect("resolved type predicate arity");
                (
                    Type::ATOM,
                    ExprKind::TypePredicate(predicate, Box::new(value)),
                )
            }
            Adapter::StrictBoolean(operation) => {
                let left = args.next().expect("resolved boolean lhs");
                let right = args.next().expect("resolved boolean rhs");
                (
                    Type::ATOM,
                    ExprKind::StrictBoolean(operation, Box::new(left), Box::new(right)),
                )
            }
            Adapter::ShortBoolean(operation) => {
                let left = args.next().expect("resolved boolean arity");
                let right = args.next().expect("resolved boolean arity");
                if !left.ty.is_atom() {
                    return Err(self.reject(
                        "EXN-TYPE",
                        "expected a boolean left operand",
                        &left.span,
                    ));
                }
                let ty = self.shapes.union([Type::ATOM, right.ty]);
                (
                    ty,
                    ExprKind::ShortBoolean(operation, Box::new(left), Box::new(right)),
                )
            }
            Adapter::MapGetDefaultRaw => return self.lower_maps_get_default(args.collect(), span),
            Adapter::MapGetRequired { .. } | Adapter::MapFetchRequired => {
                let first = args.next().expect("resolved lookup arity");
                let second = args.next().expect("resolved lookup arity");
                let (key, map) = if matches!(adapter, Adapter::MapFetchRequired) {
                    (second, first)
                } else {
                    (first, second)
                };
                return self.lower_maps_get_required(adapter, key, map);
            }
            Adapter::MapGet
            | Adapter::MapGetDefault
            | Adapter::AccessGet { .. }
            | Adapter::KeywordGet { .. } => {
                let map = args.next().expect("resolved lookup container");
                let key = args.next().expect("resolved lookup key");
                let default = args.next().map(Box::new);
                if matches!(adapter, Adapter::KeywordGet { .. })
                    || (matches!(adapter, Adapter::AccessGet { .. })
                        && self.shapes.is_list_domain(map.ty))
                {
                    return self.keyword_get(map, key, default);
                }
                // A container that may be a map or a list is read as Access
                // reads it, choosing by its value.
                if matches!(adapter, Adapter::AccessGet { .. })
                    && self.map_layouts(map.ty).is_none()
                {
                    self.reject_struct_access(&map, adapter.name())?;
                    let helper = FunctionId::new("ExNative.Native.Access", "get", 3);
                    let default = default.map_or_else(
                        || TypedExpr {
                            id: format!("{}.default", map.id),
                            span: span.clone(),
                            ty: self.shapes.atom("nil"),
                            kind: ExprKind::Atom("nil".into()),
                        },
                        |value| *value,
                    );
                    return self.lower_call(helper, None, vec![map, key, default], span);
                }
                if matches!(adapter, Adapter::MapGet | Adapter::MapGetDefault)
                    && self.map_layouts(map.ty).is_none()
                {
                    let fallback = FunctionId::new("Map", "get", 3);
                    if self
                        .definitions
                        .get(&fallback)
                        .is_some_and(|definition| definition.adapter_fallback)
                    {
                        let default = default.map_or_else(
                            || TypedExpr {
                                id: format!("{}.default", map.id),
                                span: span.clone(),
                                ty: self.shapes.atom("nil"),
                                kind: ExprKind::Atom("nil".into()),
                            },
                            |value| *value,
                        );
                        return self.lower_call(fallback, None, vec![map, key, default], span);
                    }
                }
                let entries = self.map_members(&map)?;
                self.require_map_key(key.ty, "map lookup keys", &key.span)?;
                if let [Some((domain, storage))] = entries.as_slice()
                    && let Some((field, all_keys_present)) = match &key.kind {
                        ExprKind::Atom(name) => self.known_map_field(&map, name),
                        _ => self.computed_map_field(map.ty, key.ty),
                    }
                {
                    self.record_capability(Capability::KNOWN_MAP_FIELD, adapter.name());
                    let present = all_keys_present && !self.shapes.has_partial_fields(map.ty);
                    let result = if present {
                        field
                    } else {
                        let fallback = default.as_ref().map_or(Type::ATOM, |value| value.ty);
                        self.shapes.union([field, fallback])
                    };
                    return Ok((
                        result,
                        ExprKind::MapGet {
                            map: Box::new(map),
                            key: Box::new(key),
                            default,
                            known: Some(MapFieldAccess::Map {
                                domain: *domain,
                                storage: *storage,
                                field,
                            }),
                            present,
                        },
                    ));
                }
                let fallback = default.as_ref().map_or(Type::ATOM, |value| value.ty);
                let values: Vec<_> = entries
                    .into_iter()
                    .flatten()
                    .filter_map(|(domain, value)| {
                        self.shapes
                            .map_key_layouts_overlap(domain, key.ty)
                            .then_some(value)
                    })
                    .chain(std::iter::once(fallback))
                    .collect();
                let result = self.shapes.union(values);
                (
                    result,
                    ExprKind::MapGet {
                        map: Box::new(map),
                        key: Box::new(key),
                        default,
                        known: None,
                        present: false,
                    },
                )
            }
            Adapter::MapHasKey(call) => {
                let first = args.next().expect("resolved key check arity");
                let second = args.next().expect("resolved key check arity");
                let key_first = matches!(call, MapKeyCall::Erlang | MapKeyCall::ErlangMaps);
                let (map, key) = if key_first {
                    (second, first)
                } else {
                    (first, second)
                };
                self.require_map_key(key.ty, "map lookup keys", &key.span)?;
                let rejected: Vec<_> = self
                    .shapes
                    .alternatives(&map.ty)
                    .iter()
                    .copied()
                    .filter(|&ty| TypePredicate::Map.result_for(ty, &self.shapes) == Some(false))
                    .collect();
                let bad_map = if rejected.is_empty() {
                    None
                } else {
                    self.record_capability(Capability::MAP_KEY_TYPE_CHECK, adapter.name());
                    Some(self.shapes.union(rejected))
                };
                let actor_arguments = bad_map.and_then(|term| {
                    if self.retains_arguments()
                        && self.shapes.is_sendable(key.ty)
                        && self.shapes.is_sendable(term)
                    {
                        let element = self.shapes.union([key.ty, term]);
                        Some(self.shapes.list(Some(element)))
                    } else {
                        None
                    }
                });
                (
                    Type::ATOM,
                    ExprKind::MapHasKey {
                        map: Box::new(map),
                        key: Box::new(key),
                        key_first,
                        raw_maps: call == MapKeyCall::ErlangMaps,
                        bad_map,
                        actor_arguments,
                    },
                )
            }
            Adapter::MapFetch { key_first } => {
                return self.lower_map_fetch(args, key_first);
            }
            Adapter::MapPut { map_first } => {
                return self.lower_map_put(args, map_first);
            }
            Adapter::MapReplace {
                preserve_struct_tag,
            } => {
                return self.lower_maps_update(args.collect(), preserve_struct_tag);
            }
            Adapter::MapReplacePresent => return self.lower_present_replacement(args.collect()),
            Adapter::ValidateStructResult => return self.lower_struct_result(args.collect()),
            Adapter::MapSize => {
                return self.lower_map_size(args.next().expect("resolved map_size arity"));
            }
            Adapter::MapsFromList => {
                let list = args.next().expect("resolved maps.from_list arity");
                self.map_from_list(list)?
            }
            Adapter::BitSize | Adapter::ByteSize => {
                let value = args.next().expect("resolved bitstring adapter arity");
                let alternatives = self.shapes.alternatives(&value.ty);
                // A non-bitstring is a catchable badarg even when every
                // alternative fails. Keep the argument and builtin frame.
                let can_fail = alternatives.iter().any(|ty| !ty.is_bit_sequence());
                if can_fail {
                    self.record_capability(Capability::BIT_SIZE_TYPE_CHECK, adapter.name());
                }
                let actor_arguments =
                    (can_fail && self.retains_arguments() && self.shapes.is_sendable(value.ty))
                        .then(|| self.shapes.list(Some(value.ty)));
                (
                    Type::Integer,
                    ExprKind::BitSize {
                        value: Box::new(value),
                        in_bytes: adapter == Adapter::ByteSize,
                        actor_arguments,
                    },
                )
            }
            Adapter::BinaryPart | Adapter::BinaryPartPair => {
                let args: Vec<_> = args.collect();
                let subject = &args[0];
                // A non-binary first argument still evaluates the bounds.
                // Preserve it in the BIF frame and raise badarg at runtime.
                match &args[1..] {
                    [bounds] => {
                        if !matches!(self.shapes.get(bounds.ty), Some(Shape::Tuple(fields))
                            if matches!(fields.as_slice(), [Type::Integer, Type::Integer]))
                        {
                            return Err(self.reject(
                                "EXN-TYPE",
                                "binary_part requires a {position, length} tuple of integers",
                                &bounds.span,
                            ));
                        }
                    }
                    [start, len] => {
                        for value in [start, len] {
                            if !value.ty.is_integer() {
                                return Err(self.reject(
                                    "EXN-TYPE",
                                    "binary_part requires integer positions and lengths",
                                    &value.span,
                                ));
                            }
                        }
                    }
                    _ => unreachable!("resolved binary_part arity"),
                }
                let actor_arguments =
                    (self.retains_arguments() && self.shapes.is_sendable(subject.ty)).then(|| {
                        let element = self.shapes.union(args.iter().map(|arg| arg.ty));
                        self.shapes.list(Some(element))
                    });
                (
                    Type::Binary,
                    ExprKind::BinaryPart {
                        args,
                        actor_arguments,
                    },
                )
            }
            Adapter::BinaryCopyOnce => {
                let binary = args.next().expect("resolved binary copy arity");
                (Type::Binary, ExprKind::BinaryCopy(Box::new(binary), None))
            }
            Adapter::BinaryCopy => {
                let binary = args.next().expect("resolved binary copy arity");
                let count = args.next().expect("resolved binary copy arity");
                if !binary.ty.is_binary() {
                    return Err(self.reject("EXN-TYPE", "expected a binary", &binary.span));
                }
                self.require_integer(adapter, &count)?;
                (
                    Type::Binary,
                    ExprKind::BinaryCopy(Box::new(binary), Some(Box::new(count))),
                )
            }
            Adapter::ListDuplicate => {
                let item = args.next().expect("resolved list duplicate arity");
                let count = args.next().expect("resolved list duplicate arity");
                self.require_integer(adapter, &count)?;
                (
                    self.shapes.list(Some(item.ty)),
                    ExprKind::ListDuplicate(Box::new(item), Box::new(count)),
                )
            }
            Adapter::StreamIterate | Adapter::StreamUnfold => {
                let initial = args.next().expect("resolved stream initial value");
                let next = args.next().expect("resolved stream callback");
                return self.stream_sequence(adapter, initial, next);
            }
            Adapter::StreamResource => {
                let start = args
                    .next()
                    .expect("resolved Stream.resource start callback");
                let next = args.next().expect("resolved Stream.resource next callback");
                let after = args
                    .next()
                    .expect("resolved Stream.resource cleanup callback");
                return self.stream_resource(start, next, after);
            }
            Adapter::StreamTake => {
                let take = FunctionId::new("ExNative.Native.StreamTake", "build", 2);
                return self.lower_call(take, None, args.collect(), span);
            }
            Adapter::StreamTransform(stage) => {
                let source = args.next().expect("resolved stream source");
                return self.stream_transform(source, args.collect(), stage);
            }
            Adapter::StreamFromSource(label) | Adapter::StreamComposition(label) => {
                let method = label
                    .strip_prefix("Stream.")
                    .and_then(|label| label.split_once('/').map(|(name, _arity)| name))
                    .expect("registered Stream helper label");
                let module = if matches!(adapter, Adapter::StreamComposition(_)) {
                    "ExNative.Native.StreamTransform"
                } else {
                    "ExNative.Native.StreamSources"
                };
                let source = FunctionId::new(module, method, args.len());
                return self.lower_call(source, None, args.collect(), span);
            }
            Adapter::ListSequence(operation) => {
                let list = args.next().expect("resolved list enumeration arity");
                if matches!(operation, ListOperation::Take | ListOperation::Fetch)
                    && matches!(
                        self.shapes.get(list.ty),
                        Some(
                            Shape::StreamIterate { .. }
                                | Shape::StreamUnfold { .. }
                                | Shape::StreamResource { .. }
                        )
                    )
                {
                    let bound = args.next().expect("resolved stream bound");
                    let operation = if operation == ListOperation::Take {
                        StreamOperation::Take
                    } else {
                        StreamOperation::Fetch
                    };
                    return self.consume_stream(operation, list, bound, span);
                }
                if operation == ListOperation::Fetch && self.may_be_stream(list.ty) {
                    let position = args.next().expect("resolved fetch position");
                    let fetch = FunctionId::new("ExNative.Native.EnumIndexing", "fetch", 2);
                    return self.lower_call(fetch, None, vec![list, position], span);
                }
                if operation == ListOperation::Take
                    && matches!(self.shapes.get(list.ty), Some(Shape::Struct { .. }))
                {
                    let amount = args.next().expect("resolved take amount");
                    if matches!(self.shapes.get(list.ty), Some(Shape::Struct { module, .. }) if module == "Elixir.Date.Range")
                    {
                        let take = FunctionId::new("ExNative.Native.CalendarDateRange", "take", 2);
                        return self.lower_call(take, None, vec![list, amount], span);
                    }
                    if matches!(self.shapes.get(list.ty), Some(Shape::Struct { module, .. }) if matches!(module.as_str(), "Elixir.Stream" | "Elixir.IO.Stream" | "Elixir.File.Stream"))
                    {
                        let take = FunctionId::new("ExNative.Native.EnumTake", "take", 2);
                        return self.lower_call(take, None, vec![list, amount], span);
                    }
                    return self.take_enumerable(list, amount, span);
                }
                if operation == ListOperation::Take
                    && self.shapes.function_arity(list.ty) == Some(2)
                {
                    let amount = args.next().expect("resolved take amount");
                    let take = FunctionId::new("ExNative.Native.EnumTake", "take", 2);
                    return self.lower_call(take, None, vec![list, amount], span);
                }
                if operation == ListOperation::Count && !self.shapes.is_list_domain(list.ty) {
                    let count = FunctionId::new("ExNative.Native.EnumConsumers", "count", 1);
                    return self.lower_call(count, None, vec![list], span);
                }
                if operation == ListOperation::ToList && !self.shapes.is_list_domain(list.ty) {
                    let to_list = FunctionId::new("ExNative.Native.EnumFinite", "to_list", 1);
                    return self.lower_call(to_list, None, vec![list], span);
                }
                if operation == ListOperation::Sort
                    && self.shapes.alternatives(&list.ty).iter().any(|ty| {
                        self.shapes.list_element(*ty).is_none_or(|element| {
                            element.is_some_and(|ty| {
                                !matches!(ty, Type::Integer | Type::Atom(_) | Type::Binary)
                            })
                        })
                    })
                {
                    let sort = FunctionId::new("ExNative.Native.EnumOrdering", "sort", 1);
                    return self.lower_call(sort, None, vec![list], span);
                }
                if matches!(operation, ListOperation::Min | ListOperation::Max)
                    && self.shapes.alternatives(&list.ty).iter().any(|ty| {
                        self.shapes.list_element(*ty).is_none_or(|element| {
                            element.is_some_and(|ty| !self.shapes.is_scalar(ty))
                        })
                    })
                {
                    let name = if operation == ListOperation::Min {
                        "min"
                    } else {
                        "max"
                    };
                    let source = FunctionId::new("ExNative.Native.EnumExtrema", name, 1);
                    return self.lower_call(source, None, vec![list], span);
                }
                if !self.shapes.is_list_domain(list.ty) {
                    return Err(self.reject(
                        "EXN-TYPE",
                        format!("{} requires a typed proper list", adapter.name()),
                        &list.span,
                    ));
                }
                let index = args.next().map(Box::new);
                if let Some(index) = &index {
                    self.require_integer(adapter, index)?;
                }
                let elements: Vec<_> = self
                    .shapes
                    .alternatives(&list.ty)
                    .iter()
                    .filter_map(|&ty| self.shapes.list_element(ty).flatten())
                    .collect();
                let element = (!elements.is_empty()).then(|| self.shapes.union(elements));
                let hit = if operation == ListOperation::Fetch {
                    element.map(|ty| self.shapes.tuple(vec![Type::ATOM, ty]))
                } else {
                    None
                };
                let ty = match operation {
                    ListOperation::DropExact(_) if list.ty.is_binary_list() => Type::BinaryList,
                    ListOperation::Reverse
                    | ListOperation::Take
                    | ListOperation::DropExact(_)
                    | ListOperation::ToList => self.shapes.list(element),
                    ListOperation::Count => Type::Integer,
                    ListOperation::Sum => {
                        if element.is_some_and(|ty| !ty.is_integer()) {
                            return Err(self.reject(
                                "EXN-TYPE",
                                "Enum.sum/1 requires a list of integers",
                                &list.span,
                            ));
                        }
                        self.record_capability(Capability::INTEGER_ARITHMETIC, adapter.name());
                        Type::Integer
                    }
                    ListOperation::Sort | ListOperation::Uniq => {
                        self.check_list_sequence_key(operation, element, &list.span)?;
                        self.shapes.list(element)
                    }
                    ListOperation::Fetch => self.shapes.union(hit.into_iter().chain([Type::ATOM])),
                    ListOperation::Min | ListOperation::Max => {
                        let ty = element.unwrap_or(Type::ATOM);
                        self.require_scalar_domain(
                            ty,
                            &format!("{} list elements", adapter.name()),
                            &list.span,
                        )?;
                        ty
                    }
                };
                (
                    ty,
                    ExprKind::ListSequence {
                        operation,
                        list: Box::new(list),
                        index,
                        element,
                        hit,
                        origin: matches!(operation, ListOperation::DropExact(_))
                            .then(|| self.stack_origin()),
                    },
                )
            }
            Adapter::ListAppend => {
                let left = args.next().expect("resolved list append arity");
                let right = args.next().expect("resolved list append arity");
                if !self.shapes.is_list_domain(left.ty) {
                    return Err(self.reject(
                        "EXN-TYPE",
                        "++ requires a proper left list",
                        &left.span,
                    ));
                }
                let mut elements: Vec<_> = self
                    .shapes
                    .alternatives(&left.ty)
                    .iter()
                    .filter_map(|&ty| self.shapes.list_element(ty).flatten())
                    .collect();
                if !self.shapes.is_list_domain(right.ty) {
                    return self.list_append_tail(left, right, elements);
                }
                elements.extend(
                    self.shapes
                        .alternatives(&right.ty)
                        .iter()
                        .filter_map(|&ty| self.shapes.list_element(ty).flatten()),
                );
                let element = (!elements.is_empty()).then(|| self.shapes.union(elements));
                (
                    self.shapes.list(element),
                    ExprKind::ListAppend(Box::new(left), Box::new(right)),
                )
            }
            Adapter::Maps(operation) => self.lower_maps(operation, args.collect())?,
            Adapter::MapKeyOrder => {
                let left = args.next().expect("resolved term comparison arity");
                let right = args.next().expect("resolved term comparison arity");
                self.require_map_key(left.ty, "exact term comparison", &left.span)?;
                self.require_map_key(right.ty, "exact term comparison", &right.span)?;
                (
                    Type::Integer,
                    ExprKind::MapKeyOrder(Box::new(left), Box::new(right)),
                )
            }
            Adapter::ListSubtract => {
                let left = args.next().expect("resolved list subtract arity");
                let right = args.next().expect("resolved list subtract arity");
                let Some((left_domain, left_element)) = self.list_domain(left.ty) else {
                    return Err(self.reject(
                        "EXN-TYPE",
                        "-- requires a typed proper left list",
                        &left.span,
                    ));
                };
                let Some((right_domain, right_element)) = self.list_domain(right.ty) else {
                    return Err(self.reject(
                        "EXN-TYPE",
                        "-- requires a typed proper right list",
                        &right.span,
                    ));
                };
                (
                    self.shapes.list(left_element),
                    ExprKind::ListSubtract {
                        left: Box::new(left),
                        right: Box::new(right),
                        left_domain,
                        left_element,
                        right_domain,
                        right_element,
                    },
                )
            }
            Adapter::ListMyers { nested } => {
                let left = args.next().expect("resolved Myers left list");
                let right = args.next().expect("resolved Myers right list");
                let callback = nested.then(|| args.next().expect("resolved nested Myers callback"));
                return self.list_myers(left, right, callback, span);
            }
            Adapter::ListFlatten { .. } => {
                let list = args.next().expect("resolved list flatten arity");
                if !self.shapes.is_flattenable_list(list.ty) {
                    return Err(self.reject("EXN-TYPE", "expected a proper list", &list.span));
                }
                let mut elements = flattened_elements(&self.shapes, list.ty);
                let tail = args.next().map(Box::new);
                if let Some(tail) = &tail {
                    if !self.shapes.is_list_domain(tail.ty) {
                        return Err(self.reject("EXN-TYPE", "expected a proper list", &tail.span));
                    }
                    elements.extend(
                        self.shapes
                            .alternatives(&tail.ty)
                            .iter()
                            .filter_map(|&ty| self.shapes.list_element(ty).flatten()),
                    );
                }
                let element = (!elements.is_empty()).then(|| self.shapes.union(elements));
                (
                    self.shapes.list(element),
                    ExprKind::ListFlatten {
                        list: Box::new(list),
                        tail,
                    },
                )
            }
            Adapter::ListLength => {
                let list = args.next().expect("resolved list arity");
                let can_fail = !self.shapes.is_flattenable_list(list.ty);
                if can_fail {
                    self.record_capability(Capability::INVALID_LIST_LENGTH, adapter.name());
                }
                let actor_arguments =
                    (can_fail && self.retains_arguments() && self.shapes.is_sendable(list.ty))
                        .then(|| self.shapes.list(Some(list.ty)));
                (
                    Type::Integer,
                    ExprKind::ListLength {
                        value: Box::new(list),
                        actor_arguments,
                    },
                )
            }
            Adapter::ListEndpoint(end, empty) => {
                let list = args.next().expect("resolved list endpoint arity");
                let default = args.next().map(Box::new);
                let mut values: Vec<_> = self
                    .shapes
                    .alternatives(&list.ty)
                    .iter()
                    .filter_map(|&ty| {
                        if end == ListEnd::First
                            && let Some(
                                Shape::ImproperCons { head, .. }
                                | Shape::ImproperList { item: head, .. },
                            ) = self.shapes.get(ty)
                        {
                            Some(*head)
                        } else {
                            self.shapes.list_element(ty).flatten()
                        }
                    })
                    .collect();
                match empty {
                    ListFallback::Nil => values.push(Type::ATOM),
                    ListFallback::Default => {
                        values.push(default.as_ref().expect("explicit default").ty)
                    }
                    ListFallback::Raise => {}
                }
                if empty == ListFallback::Raise || !self.shapes.is_list_domain(list.ty) {
                    self.record_capability(Capability::LIST_ACCESS, adapter.name());
                }
                let ty = if values.is_empty() {
                    Type::ATOM
                } else {
                    self.shapes.union(values)
                };
                (
                    ty,
                    ExprKind::ListEndpoint {
                        end,
                        empty,
                        list: Box::new(list),
                        default,
                    },
                )
            }
            Adapter::TupleSize => {
                let tuple = args.next().expect("resolved tuple arity");
                let can_fail = self
                    .shapes
                    .alternatives(&tuple.ty)
                    .iter()
                    .any(|&member| !matches!(self.shapes.get(member), Some(Shape::Tuple(_))));
                if can_fail {
                    self.record_capability(Capability::TUPLE_SIZE_TYPE_CHECK, adapter.name());
                }
                let actor_arguments =
                    (can_fail && self.retains_arguments() && self.shapes.is_sendable(tuple.ty))
                        .then(|| self.shapes.list(Some(tuple.ty)));
                (
                    Type::Integer,
                    ExprKind::TupleSize {
                        value: Box::new(tuple),
                        actor_arguments,
                    },
                )
            }
            Adapter::ErlangElement => unreachable!("erlang.element/2 lowers as Kernel.elem/2"),
            Adapter::TupleElement => {
                let tuple = args.next().expect("resolved tuple arity");
                let index = args.next().expect("resolved tuple index");
                let index = match index.kind {
                    ExprKind::Integer(value) if value >= 0 => {
                        usize::try_from(value).map_err(|_| {
                            self.reject(
                                "EXN-TYPE",
                                "tuple index exceeds the native index range",
                                &index.span,
                            )
                        })
                    }
                    ExprKind::Integer(_) | ExprKind::LargeInteger(_) => Err(self.reject(
                        "EXN-TYPE",
                        "tuple index is outside the supported range",
                        &index.span,
                    )),
                    _ if index.ty.is_integer() => {
                        return self.dynamic_tuple_element(tuple, index);
                    }
                    _ => Err(self.reject(
                        "EXN-UNSUPPORTED",
                        "Kernel.elem/2 requires an integer index",
                        &index.span,
                    )),
                }?;
                let mut invalid_layout = false;
                let mut members = Vec::new();
                for ty in self.shapes.alternatives(&tuple.ty) {
                    let Some(Shape::Tuple(fields)) = self.shapes.get(*ty) else {
                        invalid_layout = true;
                        continue;
                    };
                    let member = fields.get(index).copied().ok_or_else(|| {
                        self.reject(
                            "EXN-TYPE",
                            format!(
                                "tuple index {index} is out of bounds for a tuple of arity {}",
                                fields.len()
                            ),
                            span,
                        )
                    })?;
                    members.push(member);
                }
                if members.is_empty() {
                    return Err(self.reject(
                        "EXN-TYPE",
                        "expected a fixed-shape tuple",
                        &tuple.span,
                    ));
                }
                if invalid_layout {
                    self.record_capability(Capability::TUPLE_ELEMENT_TYPE_CHECK, adapter.name());
                }
                let projection = if invalid_layout
                    && self.retains_arguments()
                    && self.shapes.is_sendable(tuple.ty)
                {
                    let element = self.shapes.union([Type::Integer, tuple.ty]);
                    Projection::ActorTupleElement {
                        index,
                        arguments: self.shapes.list(Some(element)),
                    }
                } else {
                    Projection::TupleElement(index)
                };
                (
                    self.shapes.union(members),
                    ExprKind::Project {
                        value: Box::new(tuple),
                        projection,
                    },
                )
            }
            Adapter::BifEmptyEnumeration => {
                let clause = args.next().expect("resolved empty enumeration arity");
                let clause = match &clause.kind {
                    ExprKind::Atom(name) => EmptyEnumeration::from_name(name),
                    _ => None,
                }
                .expect("a helper names the clause that raises");
                self.record_capability(Capability::RAISE, adapter.name());
                (Type::ATOM, ExprKind::EmptyEnumeration(clause))
            }
            Adapter::BifInspectEnumerable => {
                let value = args.next().expect("resolved enumerable inspection arity");
                if let Some(arity) = self.shapes.function_arity(value.ty)
                    && self.shapes.function_inspection(value.ty).is_none()
                {
                    let literal = TypedExpr {
                        id: format!("{}.description", value.id),
                        span: value.span.clone(),
                        ty: Type::Binary,
                        kind: ExprKind::Binary(format!("#Function<{arity}>").into_bytes()),
                    };
                    (Type::Binary, ExprKind::Block(vec![value, literal]))
                } else {
                    return self.lower_adapter(
                        Adapter::Inspect { options: false },
                        vec![value],
                        span,
                    );
                }
            }
            Adapter::BifArgumentError => {
                let details = args.next().expect("resolved argument error details");
                let details = if let ExprKind::Binary(bytes) = details.kind {
                    BifArgumentDetails::Literal(String::from_utf8(bytes).map_err(|_| {
                        self.reject(
                            "EXN-TYPE",
                            "argument error details must be UTF-8",
                            &details.span,
                        )
                    })?)
                } else {
                    if !details.ty.is_binary() {
                        return Err(self.reject(
                            "EXN-TYPE",
                            "argument error details must be binary",
                            &details.span,
                        ));
                    }
                    BifArgumentDetails::Computed(Box::new(details))
                };
                self.record_capability(Capability::RAISE, adapter.name());
                (
                    Type::ATOM,
                    ExprKind::BifArgumentError {
                        details,
                        origin: self.source_origin(),
                    },
                )
            }
            Adapter::TupleSetElement { zero_based } => {
                let first = args.next().expect("resolved tuple update argument");
                let second = args.next().expect("resolved tuple update argument");
                let (index, tuple) = if zero_based {
                    (second, first)
                } else {
                    (first, second)
                };
                let value = args.next().expect("resolved setelement value");
                self.set_tuple_element(index, tuple, value, zero_based)
            }
        };
        Ok(kind)
    }

    fn dynamic_tuple_element(
        &mut self,
        tuple: TypedExpr,
        index: TypedExpr,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let mut has_tuple = false;
        let mut fields = Vec::new();
        for &member in self.shapes.alternatives(&tuple.ty) {
            if let Some(Shape::Tuple(members)) = self.shapes.get(member) {
                has_tuple = true;
                fields.extend(members.iter().copied());
            }
        }
        if !has_tuple {
            return Err(self.reject("EXN-TYPE", "expected a fixed-shape tuple", &tuple.span));
        }
        self.record_capability(Capability::TUPLE_ELEMENT_TYPE_CHECK, "Kernel.elem/2");
        let actor_arguments = if self.retains_arguments() && self.shapes.is_sendable(tuple.ty) {
            self.record_capability(Capability::INTEGER_ARITHMETIC, "actor tuple-element index");
            let element = self.shapes.union([Type::Integer, tuple.ty]);
            Some(self.shapes.list(Some(element)))
        } else {
            None
        };
        let result = if fields.is_empty() {
            Type::ATOM
        } else {
            self.shapes.union(fields)
        };
        Ok((
            result,
            ExprKind::DynamicTupleElement {
                tuple: Box::new(tuple),
                index: Box::new(index),
                actor_arguments,
            },
        ))
    }

    fn regex_program_input(&mut self, regex: TypedExpr) -> Result<TypedExpr, Diagnostic> {
        let program_type = self.shapes.regex_program();
        let compiled_regex = self.shapes.alternatives(&regex.ty).iter().all(|&ty| {
            matches!(self.shapes.get(ty), Some(Shape::Struct { module, fields, .. })
                if module == "Elixir.Regex" && fields.iter().any(|(name, ty)|
                    name == "re_pattern" && self.shapes.same_repr(*ty, program_type)))
        });
        if !compiled_regex {
            return Err(self.reject(
                "EXN-TYPE",
                "regex matching requires a compiled Regex value",
                &regex.span,
            ));
        }
        Ok(TypedExpr {
            id: format!("{}.program", regex.id),
            span: regex.span.clone(),
            ty: program_type,
            kind: ExprKind::Project {
                projection: Projection::StructField("re_pattern".into()),
                value: Box::new(regex),
            },
        })
    }

    fn split_options(
        &self,
        options: Option<&TypedExpr>,
        regex: bool,
        function: &str,
    ) -> Result<RegexSplitOptions, Diagnostic> {
        let defaults = RegexSplitOptions {
            parts: None,
            trim: false,
            include_captures: false,
            on: RegexCapture::First,
        };
        let Some(options) = options else {
            return Ok(defaults);
        };
        let invalid = |span: &Span| {
            self.reject(
                "EXN-CALL",
                format!("{function} requires supported literal split options"),
                span,
            )
        };
        let ExprKind::List { items, tail: None } = &options.kind else {
            return Err(invalid(&options.span));
        };
        let mut parts = None;
        let mut trim = None;
        let mut include_captures = None;
        let mut on = None;
        for item in items {
            let ExprKind::Tuple(pair) = &item.kind else {
                return Err(invalid(&item.span));
            };
            let [key, value] = pair.as_slice() else {
                return Err(invalid(&item.span));
            };
            let ExprKind::Atom(key) = &key.kind else {
                return Err(invalid(&key.span));
            };
            match (key.as_str(), &value.kind) {
                ("parts", ExprKind::Atom(value)) if value == "infinity" => {
                    parts.get_or_insert(None);
                }
                ("parts", ExprKind::Integer(value)) if *value > 0 => {
                    parts.get_or_insert(usize::try_from(*value).ok());
                }
                ("parts", ExprKind::LargeInteger(value)) if !value.starts_with('-') => {
                    parts.get_or_insert(value.parse::<usize>().ok());
                }
                ("trim", ExprKind::Atom(value)) if matches!(value.as_str(), "true" | "false") => {
                    trim.get_or_insert(value == "true");
                }
                ("include_captures", ExprKind::Atom(value))
                    if regex && matches!(value.as_str(), "true" | "false") =>
                {
                    include_captures.get_or_insert(value == "true");
                }
                ("on", _) if regex => {
                    let capture = RegexCapture::from_expression(&value.kind)
                        .ok_or_else(|| invalid(&value.span))?;
                    on.get_or_insert(capture);
                }
                _ => return Err(invalid(&value.span)),
            }
        }
        Ok(RegexSplitOptions {
            parts: parts.flatten(),
            trim: trim.unwrap_or(defaults.trim),
            include_captures: include_captures.unwrap_or(defaults.include_captures),
            on: on.unwrap_or(defaults.on),
        })
    }

    fn chardata_value(
        &mut self,
        value: TypedExpr,
        mode: ChardataMode,
    ) -> Result<TypedExpr, Diagnostic> {
        if !self.shapes.is_list_domain(value.ty) || !self.shapes.is_chardata(value.ty) {
            return Err(self.reject(
                "EXN-TYPE",
                "expected a chardata list containing integers and binaries",
                &value.span,
            ));
        }
        self.record_capability(
            Capability::UTF8_CHARDATA,
            match mode {
                ChardataMode::Io => "IO.puts/1",
                ChardataMode::Binary => "List.to_string/1",
                ChardataMode::Charlist => "List.to_charlist/1",
            },
        );
        Ok(TypedExpr {
            id: format!("{}.chardata", value.id),
            span: value.span.clone(),
            ty: Type::Binary,
            kind: ExprKind::ChardataToBinary {
                value: Box::new(value),
                mode,
            },
        })
    }

    fn cons_element(&self, items: &[TypedExpr], element: Type) -> Type {
        if let Some(frame) = self.stack.last()
            && let Some(item) = items.iter().find(
                |item| matches!(&item.kind, ExprKind::Call(target, _) if target == &frame.instance),
            )
        {
            self.shapes.fold_cons(item.ty, element)
        } else {
            element
        }
    }

    fn list_literal(
        &mut self,
        items: Vec<TypedExpr>,
        tail: Option<Box<TypedExpr>>,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        Ok({
            self.record_capability(Capability::TYPED_LIST, "list literal");
            if tail
                .as_ref()
                .is_some_and(|tail| !self.shapes.is_list_domain(tail.ty))
            {
                let tail = tail.expect("explicit cons tail");
                let members = self.shapes.alternatives(&tail.ty).to_vec();
                let terminals: BTreeMap<_, _> = members
                    .iter()
                    .filter_map(|&member| match self.shapes.get(member) {
                        Some(Shape::ImproperList { item, terminal }) => {
                            Some((terminal.canonical_key(), *item))
                        }
                        _ => None,
                    })
                    .collect();
                let layouts: Vec<_> = members
                    .iter()
                    .map(|&member| {
                        if matches!(self.shapes.get(member), Some(Shape::RecursiveList(_))) {
                            // Match recursive_list in the emitter. Nested lists become
                            // branches and only their scalar leaves widen the tail.
                            let mut leaves = flattened_elements(&self.shapes, member);
                            for item in &items {
                                leaves.extend(flattened_elements(&self.shapes, item.ty));
                            }
                            let leaf = self.shapes.union(leaves);
                            self.shapes.recursive_list(leaf)
                        } else if let Some(element) = self.shapes.list_element(member) {
                            let output = self
                                .shapes
                                .union(items.iter().map(|item| item.ty).chain(element));
                            let output = self.cons_element(&items, output);
                            self.shapes.cons_list(
                                Some(output),
                                items.iter().map(|item| item.ty),
                                member,
                            )
                        } else if let Some((item, terminal)) = match self.shapes.get(member) {
                            Some(Shape::ImproperList { item, terminal }) => {
                                Some((*item, *terminal))
                            }
                            _ => terminals
                                .get(&member.canonical_key())
                                .map(|&item| (item, member)),
                        } {
                            let item = self
                                .shapes
                                .union(items.iter().map(|item| item.ty).chain([item]));
                            self.shapes.improper_list(item, terminal)
                        } else {
                            items.iter().rev().fold(member, |tail, item| {
                                self.shapes.improper_cons(item.ty, tail)
                            })
                        }
                    })
                    .collect();
                let ty = self.shapes.union(layouts.iter().copied());
                (
                    ty,
                    ExprKind::ConsVariants {
                        items,
                        tail,
                        layouts,
                    },
                )
            } else {
                let mut elements: Vec<_> = items
                    .iter()
                    .map(|item| (item.ty, item.first_tuple_atom()))
                    .collect();
                if let Some(tail) = &tail {
                    for &member in self.shapes.alternatives(&tail.ty) {
                        elements.extend(
                            self.shapes
                                .list_element(member)
                                .expect("typed proper list")
                                .map(|element| (element, None)),
                        );
                    }
                }
                // A single element already has the required layout. Rebuilding
                // its union would unfold a recursive handler input on every
                // pass, as in a rethrow of [reason].
                let element = match elements.as_slice() {
                    [] => None,
                    [(ty, None)] => Some(*ty),
                    _ => Some(self.shapes.union_with_tags(elements)),
                };
                let element = element.map(|ty| self.cons_element(&items, ty));
                let layout = if let Some(tail) = &tail {
                    self.shapes
                        .cons_list(element, items.iter().map(|item| item.ty), tail.ty)
                } else {
                    self.shapes.list(element)
                };
                (layout, ExprKind::List { items, tail })
            }
        })
    }

    fn require_scalar_domain(&self, ty: Type, role: &str, span: &Span) -> Result<(), Diagnostic> {
        if self.shapes.is_scalar(ty) {
            Ok(())
        } else {
            Err(self.reject(
                "EXN-TYPE",
                format!("{role} currently require scalar alternatives"),
                span,
            ))
        }
    }

    fn check_list_sequence_key(
        &self,
        operation: ListOperation,
        element: Option<Type>,
        span: &Span,
    ) -> Result<(), Diagnostic> {
        let Some(element) = element else {
            return Ok(());
        };
        match operation {
            ListOperation::Uniq => self.require_map_key(element, "Enum.uniq/1 items", span),
            ListOperation::Sort
                if matches!(element, Type::Integer | Type::Atom(_) | Type::Binary) =>
            {
                Ok(())
            }
            ListOperation::Sort => Err(self.reject(
                "EXN-TYPE",
                "Enum.sort/1 requires a list of integers, atoms or binaries",
                span,
            )),
            _ => unreachable!("only sorting and uniqueness check their list keys here"),
        }
    }

    fn require_map_key(&self, ty: Type, role: &str, span: &Span) -> Result<(), Diagnostic> {
        if self.shapes.is_map_key(ty) {
            return Ok(());
        }
        Err(self.reject(
            "EXN-TYPE",
            format!("{role} require scalars, lists, or tuples with supported elements"),
            span,
        ))
    }

    fn regex_run_options(&self, options: TypedExpr) -> Result<RegexRun, Diagnostic> {
        let unsupported = |span: &Span| {
            self.reject(
                "EXN-UNSUPPORTED",
                "regex capture calls require literal :capture and :return options and integer offsets",
                span,
            )
        };
        let ExprKind::List { items, tail: None } = options.kind else {
            return Err(unsupported(&options.span));
        };
        let mut resolved = RegexRun::default();
        let mut seen = BTreeSet::new();
        for item in items {
            let ExprKind::Tuple(fields) = item.kind else {
                return Err(unsupported(&item.span));
            };
            let Ok([key, value]): Result<[TypedExpr; 2], _> = fields.try_into() else {
                return Err(unsupported(&item.span));
            };
            let ExprKind::Atom(key) = key.kind else {
                return Err(unsupported(&key.span));
            };
            if key == "offset" && value.ty.is_integer() {
                resolved.offsets.push(value);
                continue;
            }
            let first = seen.insert(key.clone());
            match key.as_str() {
                "capture" => {
                    let mode = RegexCapture::from_expression(&value.kind)
                        .ok_or_else(|| unsupported(&value.span))?;
                    if first {
                        resolved.capture = mode;
                    }
                }
                "return" => match &value.kind {
                    ExprKind::Atom(name) if name == "binary" => {}
                    ExprKind::Atom(name) if name == "index" => resolved.indices |= first,
                    _ => return Err(unsupported(&value.span)),
                },
                _ => return Err(unsupported(&value.span)),
            }
        }
        Ok(resolved)
    }

    fn compiled_regex(
        &mut self,
        source: TypedExpr,
        options: Vec<RegexOption>,
        raising: bool,
        erlang: bool,
        span: &Span,
    ) -> (Type, ExprKind) {
        let atom = |shapes: &mut Shapes, id: String, name: &str| TypedExpr {
            id,
            span: span.clone(),
            ty: shapes.atom(name),
            kind: ExprKind::Atom(name.into()),
        };
        let items: Vec<_> = options
            .iter()
            .enumerate()
            .map(|(index, option)| {
                let id = format!("{}.option.{index}", source.id);
                match option.atom_name() {
                    Some(name) => atom(&mut self.shapes, id, name),
                    None => TypedExpr {
                        span: span.clone(),
                        ty: self.shapes.tuple(vec![Type::ATOM; 2]),
                        kind: ExprKind::Tuple(vec![
                            atom(&mut self.shapes, format!("{id}.key"), "newline"),
                            atom(&mut self.shapes, format!("{id}.value"), "anycrlf"),
                        ]),
                        id,
                    },
                }
            })
            .collect();
        let element =
            (!items.is_empty()).then(|| self.shapes.union(items.iter().map(|item| item.ty)));
        let terms = TypedExpr {
            id: format!("{}.options", source.id),
            span: span.clone(),
            ty: self.shapes.list(element),
            kind: ExprKind::List { items, tail: None },
        };
        let program = self.shapes.regex_program();
        let regex = if erlang {
            program
        } else {
            self.shapes.struct_type(
                "Elixir.Regex".into(),
                vec![
                    ("opts".into(), terms.ty),
                    ("re_pattern".into(), program),
                    ("source".into(), Type::Binary),
                ],
                &["re_pattern".into(), "source".into(), "opts".into()],
            )
        };
        let (ty, result) = if raising {
            (regex, None)
        } else {
            let success = self.shapes.tuple(vec![Type::ATOM, regex]);
            let charlist = self.shapes.list(Some(Type::Integer));
            let reason = self.shapes.tuple(vec![charlist, Type::Integer]);
            let failure = self.shapes.tuple(vec![Type::ATOM, reason]);
            (
                self.shapes
                    .union_with_tags([(success, Some("ok")), (failure, Some("error"))]),
                Some(RegexCompileResult { success, failure }),
            )
        };
        (
            ty,
            ExprKind::RegexCompile {
                source: Box::new(source),
                options,
                terms: (!erlang).then(|| Box::new(terms)),
                result,
            },
        )
    }

    fn invalid_regex_modifiers(
        &mut self,
        source: TypedExpr,
        unrecognized: &[u8],
        span: &Span,
    ) -> (Type, ExprKind) {
        let id = source.id.clone();
        let term = |label: &str, ty, kind| TypedExpr {
            id: format!("{id}.regex.{label}"),
            span: span.clone(),
            ty,
            kind,
        };
        let invalid = self.shapes.atom("invalid_option");
        let error = self.shapes.atom("error");
        let reason = self.shapes.tuple(vec![invalid, Type::Binary]);
        let result = self.shapes.tuple(vec![error, reason]);
        let reason = term(
            "reason",
            reason,
            ExprKind::Tuple(vec![
                term(
                    "invalid-option",
                    invalid,
                    ExprKind::Atom("invalid_option".into()),
                ),
                term(
                    "unrecognized",
                    Type::Binary,
                    ExprKind::Binary(unrecognized.to_vec()),
                ),
            ]),
        );
        let result = term(
            "error",
            result,
            ExprKind::Tuple(vec![
                term("error-tag", error, ExprKind::Atom("error".into())),
                reason,
            ]),
        );
        (result.ty, ExprKind::Block(vec![source, result]))
    }

    fn list_append_tail(
        &mut self,
        left: TypedExpr,
        right: TypedExpr,
        mut elements: Vec<Type>,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        if elements.is_empty() {
            return Ok((right.ty, ExprKind::Block(vec![left, right])));
        }
        let alternatives = self.shapes.alternatives(&right.ty).to_vec();
        let mut terminals = Vec::with_capacity(alternatives.len());
        for &ty in &alternatives {
            let terminal = match self.shapes.get(ty) {
                Some(Shape::ImproperCons { .. }) => {
                    let (heads, terminal) = self.shapes.cons_prefix(ty);
                    elements.extend(heads);
                    Some(terminal)
                }
                Some(Shape::ImproperList { item, terminal }) => {
                    elements.push(*item);
                    Some(*terminal)
                }
                Some(Shape::RecursiveList(_)) => {
                    return Err(self.reject(
                        "EXN-TYPE",
                        "++ requires a finite element layout for a recursive right list",
                        &right.span,
                    ));
                }
                _ => match self.shapes.list_element(ty) {
                    Some(element) => {
                        elements.extend(element);
                        None
                    }
                    None => Some(ty),
                },
            };
            terminals.push(terminal);
        }
        let element = self.shapes.union(elements);
        let layouts: Vec<_> = terminals
            .into_iter()
            .map(|terminal| match terminal {
                Some(terminal) => self.shapes.improper_list(element, terminal),
                None => self.shapes.list(Some(element)),
            })
            .collect();
        let ty = self
            .shapes
            .union(alternatives.into_iter().chain(layouts.iter().copied()));
        self.record_capability(Capability::LIST_APPEND_TAIL, "++");
        Ok((
            ty,
            ExprKind::ListAppendTail {
                left: Box::new(left),
                right: Box::new(right),
                element,
                layouts,
            },
        ))
    }

    fn map_insert(
        &mut self,
        map: TypedExpr,
        key: TypedExpr,
        value: TypedExpr,
        map_first: bool,
        require_present: bool,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        self.require_map_key(key.ty, "map insertion keys", &key.span)?;
        let entries = self.map_members(&map)?;
        let result = if require_present {
            self.exact_map_update_layout(map.ty, entries, &key, value.ty)
        } else {
            let storage = self.map_insert_layout(entries, key.ty, value.ty);
            self.inserted_fields_layout(map.ty, &key, value.ty, storage)
        };
        Ok((
            result,
            ExprKind::MapPut {
                map: Box::new(map),
                key: Box::new(key),
                value: Box::new(value),
                map_first,
                require_present,
            },
        ))
    }

    /// Access serves a struct through its module's own callbacks, which a
    /// struct value's module cannot select natively yet.
    fn reject_struct_access(
        &self,
        container: &TypedExpr,
        function: &str,
    ) -> Result<(), Diagnostic> {
        let structs = self
            .shapes
            .alternatives(&container.ty)
            .iter()
            .any(|&ty| matches!(self.shapes.get(ty), Some(Shape::Struct { .. })));
        if structs {
            return Err(self.reject(
                "EXN-UNSUPPORTED",
                format!("{function} on a struct calls the struct module's own Access callback, which native programs cannot select yet"),
                &container.span,
            ));
        }
        Ok(())
    }

    fn map_members(&self, value: &TypedExpr) -> Result<Vec<Option<(Type, Type)>>, Diagnostic> {
        self.map_layouts(value.ty)
            .ok_or_else(|| self.reject("EXN-TYPE", "expected a typed map", &value.span))
    }

    fn known_map_field(&self, expression: &TypedExpr, name: &str) -> Option<(Type, bool)> {
        let mut expression = expression;
        let mut visited = BTreeSet::new();
        let mut present = true;
        loop {
            present &= !self.shapes.has_partial_fields(expression.ty);
            if let Some(Shape::Map(_, Some(fields))) = self.shapes.get(expression.ty)
                && let Some(&field) = fields.get(name)
            {
                return Some((field, present));
            }
            match &expression.kind {
                ExprKind::Block(items) => expression = items.last()?,
                ExprKind::Call(target, _) if visited.insert(target) => {
                    expression = &self.lowered.get(target)?.body;
                }
                ExprKind::Map(entries) => {
                    for (key, value) in entries.iter().rev() {
                        match &key.kind {
                            ExprKind::Atom(atom) if atom == name => {
                                return Some((value.ty, present));
                            }
                            ExprKind::Atom(_) => {}
                            _ if self.shapes.overlaps(key.ty, Type::ATOM) => return None,
                            _ => {}
                        }
                    }
                    return None;
                }
                _ => return None,
            }
        }
    }

    fn map_layouts(&self, ty: Type) -> Option<Vec<Option<(Type, Type)>>> {
        self.shapes
            .alternatives(&ty)
            .iter()
            .map(|&member| match self.shapes.get(member) {
                Some(Shape::Map(fields, _)) => Some(*fields),
                _ => None,
            })
            .collect()
    }

    /// A literal list can establish which occurrence supplies an atom.
    /// Keep the lookup itself, including evaluation of the default and
    /// later entries. An earlier unknown key can shadow a known one.
    fn literal_keyword_atom(&self, list: &TypedExpr, key: &TypedExpr) -> Option<Type> {
        let wanted = self.shapes.singleton_atom(key.ty)?;
        let ExprKind::List { items, tail: None } = &list.kind else {
            return None;
        };
        for item in items {
            let ExprKind::Tuple(pair) = &item.kind else {
                return None;
            };
            let [name, value] = pair.as_slice() else {
                return None;
            };
            if self.shapes.singleton_atom(name.ty)? == wanted {
                return value.ty.is_atom().then_some(value.ty);
            }
        }
        None
    }

    fn keyword_get(
        &mut self,
        list: TypedExpr,
        key: TypedExpr,
        default: Option<Box<TypedExpr>>,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        if !key.ty.is_atom() {
            return Err(self.reject("EXN-TYPE", "keyword lookup requires an atom key", &key.span));
        }
        let (domain, element) = self
            .list_domain(list.ty)
            .ok_or_else(|| self.invalid_keyword_list(&list.span))?;
        let mut possible = None;
        // During module validation a missing adapter is exactly nil.
        // Elsewhere a runtime write can still supply the field and the
        // configured-receiver pass needs the unbounded atom until it
        // can prove which modules the key can name.
        let fallback = if let Some(value) = &default {
            value.ty
        } else if self.in_module_load() {
            self.shapes.atom("nil")
        } else {
            Type::ATOM
        };
        let mut values = vec![fallback];
        if let Some(element) = element {
            let entries = self.shapes.alternatives(&element);
            if (self.shapes.has_tuple_tags(element) || self.in_module_load())
                && let Some(keys) = self.read_key_choices(&key)
                && !keys.is_empty()
            {
                possible = Some(
                    entries
                        .iter()
                        .map(|&entry| {
                            let names = match self.shapes.get(entry) {
                                Some(Shape::Tuple(pair)) if self.in_module_load() => {
                                    pair.first().and_then(|&tag| self.shapes.exact_atoms(tag))
                                }
                                _ => None,
                            };
                            keys.iter().any(|key| {
                                names.is_none_or(|names| names.contains(key))
                                    && self.shapes.may_have_tuple_tag(element, entry, key)
                            })
                        })
                        .collect::<Box<[bool]>>(),
                );
            }
            for (index, &entry) in entries.iter().enumerate() {
                if self.shapes.lacks_tuple_key(entry) {
                    continue;
                }
                let Some(Shape::Tuple(fields)) = self.shapes.get(entry) else {
                    return Err(self.invalid_keyword_list(&list.span));
                };
                let [Type::Atom(_), value] = fields.as_slice() else {
                    return Err(self.invalid_keyword_list(&list.span));
                };
                if possible.as_ref().is_none_or(|allowed| allowed[index]) {
                    values.push(*value);
                }
            }
        }
        let output = self.shapes.union(values);
        let output = if output.is_atom() {
            self.literal_keyword_atom(&list, &key).unwrap_or(output)
        } else {
            output
        };
        self.record_capability(Capability::KEYWORD_LOOKUP, "typed keyword lookup");
        Ok((
            output,
            ExprKind::KeywordGet {
                list: Box::new(list),
                key: Box::new(key),
                default,
                domain,
                element,
                possible,
            },
        ))
    }

    fn invalid_keyword_list(&self, span: &Span) -> Diagnostic {
        self.reject(
            "EXN-TYPE",
            "keyword lookup requires a proper list of atom-key pairs",
            span,
        )
    }

    fn map_insert_layout(
        &mut self,
        entries: Vec<Option<(Type, Type)>>,
        key: Type,
        value: Type,
    ) -> Type {
        let mut keys = vec![key];
        let mut values = vec![value];
        for (key, value) in entries.into_iter().flatten() {
            keys.push(key);
            values.push(value);
        }
        let fields = (self.shapes.union(keys), self.shapes.union(values));
        self.shapes.map(Some(fields))
    }

    fn require_integer(&self, adapter: Adapter, argument: &TypedExpr) -> Result<(), Diagnostic> {
        if !argument.ty.is_integer() {
            return Err(self.reject(
                "EXN-TYPE",
                format!("{} requires an integer for this argument", adapter.name()),
                &argument.span,
            ));
        }
        Ok(())
    }

    fn actor_error(&self, operation: &str, span: &Span) -> Diagnostic {
        let mut error = match self.target {
            Target::Native => self.reject(
                "EXN-TARGET",
                format!("{operation} requires the actor target; build with --actor"),
                span,
            ),
            Target::Actor => self.reject(
                "EXN-ACTOR-UNSUPPORTED",
                format!("{operation} is not available in the actor backend yet"),
                span,
            ),
        };
        error.path = self.path(operation);
        error.path.push("actors".into());
        error
    }

    fn require_sendable(&self, value: &TypedExpr) -> Result<(), Diagnostic> {
        if self.shapes.is_sendable(value.ty) {
            Ok(())
        } else {
            Err(self.reject(
                "EXN-ACTOR-UNSUPPORTED",
                "this layout cannot cross the actor boundary",
                &value.span,
            ))
        }
    }

    fn require_process_name(&self, value: &TypedExpr) -> Result<(), Diagnostic> {
        if value.ty.is_atom() {
            Ok(())
        } else {
            Err(self.reject("EXN-TYPE", "process names must be atoms", &value.span))
        }
    }

    fn is_split_pattern_list(&self, ty: Type) -> bool {
        matches!(
            self.shapes.list_element(ty),
            Some(None | Some(Type::Binary))
        ) || matches!(
            self.shapes.get(ty),
            Some(Shape::Tuple(fields))
                if matches!(fields.as_slice(), [Type::Atom(_), reference]
                    if matches!(self.shapes.get(*reference), Some(Shape::BinaryPatternReference)))
        )
    }
    fn observe_monitor_message(&mut self, pid: Type, reference: Type) -> Type {
        let message = self.monitor_message(pid, reference, Type::ATOM);
        self.observed_messages.insert_down(message);
        message
    }

    fn observe_tagged_monitor_message(&mut self, pid: Type, reference: Type, tag: Type) -> Type {
        let message = self.monitor_message(pid, reference, tag);
        self.observed_messages.insert((message, None));
        message
    }

    fn monitor_message(&mut self, pid: Type, reference: Type, tag: Type) -> Type {
        let reason = self.provisional_actor_exit();
        self.shapes
            .tuple(vec![tag, reference, Type::ATOM, pid, reason])
    }

    fn monitor_tag_type(&mut self, options: Type) -> Type {
        let mut tags = vec![Type::ATOM];
        for &list in self.shapes.alternatives(&options) {
            if let Some(Some(item)) = self.shapes.list_element(list) {
                for &member in self.shapes.alternatives(&item) {
                    if let Some(Shape::Tuple(fields)) = self.shapes.get(member)
                        && let [key, tag] = fields.as_slice()
                        && self
                            .shapes
                            .alternatives(key)
                            .iter()
                            .any(|member| member.is_atom())
                    {
                        tags.push(*tag);
                    }
                }
            }
        }
        self.shapes.union(tags)
    }

    fn foreign_call(
        &mut self,
        declaration: TypedExpr,
        arguments: TypedExpr,
        scoped: bool,
        library: Option<TypedExpr>,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let ExprKind::Binary(source) = &declaration.kind else {
            return Err(self.reject(
                "EXN-FFI",
                "expected a literal C function declaration",
                &declaration.span,
            ));
        };
        let prototype = Prototype::parse(source)
            .map_err(|message| self.reject("EXN-FFI", message, &declaration.span))?;
        match (&prototype.result, scoped) {
            (CValue::Handle(_), false) => {
                return Err(self.reject(
                    "EXN-FFI",
                    "a C handle result requires ExNative.FFI.with_handle/4",
                    &declaration.span,
                ));
            }
            (CValue::Scalar(_) | CValue::Record(_), true) => {
                return Err(self.reject(
                    "EXN-FFI",
                    "a C handle acquisition must return a named struct pointer",
                    &declaration.span,
                ));
            }
            _ => {}
        }
        let ExprKind::List { items, tail: None } = arguments.kind else {
            return Err(self.reject(
                "EXN-FFI",
                "C arguments require a literal proper list",
                &arguments.span,
            ));
        };
        if items.len() != prototype.parameters.len() {
            return Err(self.reject(
                "EXN-FFI",
                format!(
                    "{} takes {} Elixir arguments, received {}",
                    prototype.symbol,
                    prototype.parameters.len(),
                    items.len()
                ),
                &arguments.span,
            ));
        }
        let mut callback = None;
        for (index, (item, parameter)) in items.iter().zip(&prototype.parameters).enumerate() {
            if let Parameter::Callback(signature) = parameter {
                if scoped || self.target == Target::Actor {
                    return Err(self.reject(
                        "EXN-FFI",
                        "scoped C callbacks require a native direct C call",
                        &item.span,
                    ));
                }
                callback = Some(Box::new(ForeignInvocation {
                    index,
                    body: self.foreign_callback(item, signature)?,
                }));
                continue;
            }
            let expected = parameter
                .elixir(&mut self.shapes)
                .expect("checked callback parameter");
            if !self.shapes.same_repr(item.ty, expected) {
                let expected = match parameter {
                    Parameter::Value(CValue::Record(_)) | Parameter::BorrowedArray { .. } => {
                        "a matching tuple".into()
                    }
                    Parameter::Value(CValue::Handle(_)) => "a borrowed handle".into(),
                    _ => format!("an Elixir {expected:?}"),
                };
                return Err(self.reject(
                    "EXN-FFI",
                    format!(
                        "C argument {} requires {} for {}",
                        index + 1,
                        expected,
                        parameter.name()
                    ),
                    &item.span,
                ));
            }
        }
        if prototype.result.contains(Scalar::U64) {
            self.record_capability(Capability::C_FFI_UNSIGNED, "uint64_t return type");
        }
        if prototype.result.contains(Scalar::F32) || prototype.result.contains(Scalar::F64) {
            self.record_capability(Capability::FLOAT_ARITHMETIC, "C floating-point return");
        }
        Ok((
            prototype.result.elixir(&mut self.shapes),
            ExprKind::ForeignCall {
                prototype,
                library: library.map(Box::new),
                arguments: items,
                callback,
            },
        ))
    }

    fn foreign_callback(
        &mut self,
        callback: &TypedExpr,
        signature: &Callback,
    ) -> Result<TypedExpr, Diagnostic> {
        if !self
            .shapes
            .alternatives(&callback.ty)
            .iter()
            .all(|&ty| self.shapes.function_arity(ty) == Some(signature.args.len()))
        {
            return Err(self.reject(
                "EXN-FFI",
                format!(
                    "C callback must resolve to a function of arity {}",
                    signature.args.len()
                ),
                &callback.span,
            ));
        }
        let reference = TypedExpr {
            id: format!("{}.ffi.callback", callback.id),
            span: callback.span.clone(),
            ty: callback.ty,
            kind: ExprKind::ForeignCallback,
        };
        let mut args = Vec::new();
        for (index, &scalar) in signature.args.iter().enumerate() {
            match scalar {
                Scalar::U64 => {
                    self.record_capability(Capability::C_FFI_UNSIGNED, "uint64_t callback argument")
                }
                Scalar::F32 | Scalar::F64 => self.record_capability(
                    Capability::FLOAT_ARITHMETIC,
                    "C floating-point callback argument",
                ),
                _ => {}
            }
            args.push(TypedExpr {
                id: format!("{}.ffi.callback.arg{index}", callback.id),
                span: callback.span.clone(),
                ty: scalar.elixir(),
                kind: ExprKind::ForeignCallbackArg(index),
            });
        }
        let id = format!("{}.ffi.invoke", callback.id);
        let (ty, kind) = self.invoke_values(&id, &callback.span, reference, args)?;
        if signature.result != Scalar::Void && !self.shapes.same_repr(ty, signature.result.elixir())
        {
            return Err(self.reject(
                "EXN-FFI",
                format!(
                    "C callback must return an Elixir {:?} for {}",
                    signature.result.elixir(),
                    signature.result.name()
                ),
                &callback.span,
            ));
        }
        self.record_capability(Capability::SCOPED_C_CALLBACK, "synchronous C callback");
        Ok(TypedExpr {
            id,
            span: callback.span.clone(),
            ty,
            kind,
        })
    }

    fn foreign_scope(
        &mut self,
        acquisition: TypedExpr,
        arguments: TypedExpr,
        cleanup: TypedExpr,
        callback: TypedExpr,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let (handle_type, acquire) = self.foreign_call(acquisition, arguments, true, None)?;
        let ExprKind::ForeignCall {
            prototype: acquire,
            library: None,
            arguments,
            callback: None,
        } = acquire
        else {
            unreachable!("validated acquisition call");
        };
        let ExprKind::Binary(source) = &cleanup.kind else {
            return Err(self.reject(
                "EXN-FFI",
                "expected a literal C release declaration",
                &cleanup.span,
            ));
        };
        let release = Prototype::parse(source)
            .map_err(|message| self.reject("EXN-FFI", message, &cleanup.span))?;
        if release.result != CValue::Scalar(Scalar::Void)
            || release.parameters != [Parameter::Value(acquire.result.clone())]
        {
            return Err(self.reject(
                "EXN-FFI",
                "a C release function must return void and take the acquired handle type",
                &cleanup.span,
            ));
        }
        let captured = TypedExpr {
            id: format!("{}.ffi.callback", callback.id),
            span: callback.span.clone(),
            ty: callback.ty,
            kind: ExprKind::ForeignCallback,
        };
        let resource = TypedExpr {
            id: format!("{}.ffi.handle", callback.id),
            span: span.clone(),
            ty: handle_type,
            kind: ExprKind::ForeignResource,
        };
        let (ty, kind) = self.invoke_values(&callback.id, span, captured, vec![resource])?;
        if self.shapes.contains_foreign_handle(ty) {
            return Err(self.reject(
                "EXN-FFI",
                "a borrowed C handle cannot escape its callback",
                &callback.span,
            ));
        }
        let body = TypedExpr {
            id: format!("{}.ffi.body", callback.id),
            span: span.clone(),
            ty,
            kind,
        };
        self.record_capability(Capability::C_FFI_OWNED, "scoped C handle");
        Ok((
            ty,
            ExprKind::ForeignScope {
                acquire,
                release,
                arguments,
                callback: Box::new(callback),
                body: Box::new(body),
            },
        ))
    }

    fn regex_replacement_global(&self, options: &TypedExpr) -> Result<bool, Diagnostic> {
        let unsupported = || {
            self.reject(
                "EXN-UNSUPPORTED",
                "Regex.replace/4 requires a literal options list",
                &options.span,
            )
        };
        let ExprKind::List { items, tail: None } = &options.kind else {
            return Err(unsupported());
        };
        let mut global = None;
        for item in items {
            let ExprKind::Tuple(fields) = &item.kind else {
                return Err(unsupported());
            };
            let [key, value] = fields.as_slice() else {
                return Err(unsupported());
            };
            let ExprKind::Atom(key) = &key.kind else {
                return Err(unsupported());
            };
            if !matches!(
                &value.kind,
                ExprKind::Atom(_) | ExprKind::Integer(_) | ExprKind::Float(_) | ExprKind::Binary(_)
            ) {
                return Err(unsupported());
            }
            if key == "global" {
                global.get_or_insert_with(
                    || !matches!(&value.kind, ExprKind::Atom(name) if name == "false"),
                );
            }
        }
        Ok(global.unwrap_or(true))
    }

    fn regex_replacement_callback(
        &mut self,
        replacement: &TypedExpr,
        span: &Span,
    ) -> Result<(usize, Box<TypedExpr>), Diagnostic> {
        let mut arities = BTreeSet::new();
        for &ty in self.shapes.alternatives(&replacement.ty) {
            let function = self.callable(ty, &replacement.span)?;
            arities.insert(function.target.arity - function.captures.len());
        }
        let Some(arity) = arities.first().copied().filter(|_| arities.len() == 1) else {
            return Err(self.reject(
                "EXN-UNSUPPORTED",
                "regex replacement callback alternatives must have the same arity",
                &replacement.span,
            ));
        };
        let captured = TypedExpr {
            id: format!("{}.replacement", replacement.id),
            span: replacement.span.clone(),
            ty: replacement.ty,
            kind: ExprKind::RegexReplacement,
        };
        let args = (0..arity)
            .map(|index| TypedExpr {
                id: format!("{}.capture.{index}", replacement.id),
                span: span.clone(),
                ty: Type::Binary,
                kind: ExprKind::RegexReplacementCapture(index),
            })
            .collect();
        let (ty, kind) = self.invoke_values(&replacement.id, span, captured, args)?;
        let body = TypedExpr {
            id: format!("{}.callback", replacement.id),
            span: span.clone(),
            ty,
            kind,
        };
        if !body.ty.is_binary() {
            self.record_capability(Capability::IODATA, "Regex.replace callback");
        }
        self.record_capability(Capability::REGEX_REPLACE_CALLBACK, "Regex.replace callback");
        Ok((arity, Box::new(body)))
    }

    fn observe_exit_message(&mut self, pid: Type) -> Type {
        let reason = self.provisional_actor_exit();
        // Carry the fixed tag through both immediate and whole-program mailbox inference.
        let message = self
            .shapes
            .tagged_tuple(vec![Type::ATOM, pid, reason], "EXIT");
        self.observed_messages.insert((message, None));
        message
    }

    fn provisional_actor_exit(&mut self) -> Type {
        if self
            .shapes
            .recursive_actor_exit_body(self.actor_exit)
            .is_some()
        {
            return self.actor_exit;
        }
        self.shapes
            .union(std::iter::once(self.actor_exit).chain(self.observed_exits.iter()))
    }

    fn require_local_pid(&self, value: &TypedExpr) -> Result<(), Diagnostic> {
        if matches!(self.shapes.get(value.ty), Some(Shape::ActorPid)) {
            Ok(())
        } else {
            Err(self.reject("EXN-TYPE", "expected a local PID", &value.span))
        }
    }
}

fn known_spawn_monitor(options: &TypedExpr) -> Option<bool> {
    let ExprKind::List { items, tail: None } = &options.kind else {
        return None;
    };
    let mut known = Some(false);
    for item in items {
        match &item.kind {
            ExprKind::Atom(name) if name == "monitor" => return Some(true),
            ExprKind::Atom(_) => {}
            ExprKind::Tuple(fields) => match fields.first().map(|field| &field.kind) {
                Some(ExprKind::Atom(name)) if name == "monitor" && fields.len() == 2 => {
                    return Some(true);
                }
                Some(ExprKind::Atom(_)) => {}
                _ => known = None,
            },
            _ => known = None,
        }
    }
    known
}

pub fn actor_division_name(kind: &ExprKind) -> Option<&'static str> {
    match kind {
        ExprKind::IntegerBinary(operation, left, right)
            if left.ty.is_integer()
                && right.ty.is_integer()
                && !matches!(right.kind, ExprKind::Integer(n) if n != 0)
                && !matches!(right.kind, ExprKind::LargeInteger(_)) =>
        {
            match operation {
                BinaryOp::Divide => Some("div"),
                BinaryOp::Remainder => Some("rem"),
                _ => None,
            }
        }
        _ => None,
    }
}

pub fn cond_failure_span<'a>(kind: &'a ExprKind, shapes: &Shapes) -> Option<&'a Span> {
    let ExprKind::Cond(clauses) = kind else {
        return None;
    };
    let definitely_truthy = clauses.iter().any(|(condition, _)| {
        !shapes.alternatives(&condition.ty).iter().any(|member| member.is_atom())
            || matches!(&condition.kind, ExprKind::Atom(value) if !matches!(value.as_str(), "false" | "nil"))
    });
    if definitely_truthy {
        None
    } else {
        clauses.last().map(|(condition, _)| &condition.span)
    }
}

fn bad_boolean_term(kind: &ExprKind) -> Option<Type> {
    match kind {
        ExprKind::BadBoolean { value, .. } => Some(value.ty),
        _ => None,
    }
}

fn erlang_error_term(kind: &ExprKind) -> Option<Type> {
    match kind {
        ExprKind::ErlangRaise {
            origin: Some(RaiseOrigin::Forwarded),
            ..
        } => None,
        ExprKind::ErlangRaise { reason, .. } => Some(reason.ty),
        ExprKind::ErlangStringLength(call) => Some(call.error),
        ExprKind::JaroSimilarity { error, .. } | ExprKind::UnicodeTitlecase { error, .. } => {
            Some(*error)
        }
        _ => None,
    }
}

fn match_exception_term(kind: &ExprKind) -> Option<(MatchException, Type)> {
    if let ExprKind::ErlangMatchRaise {
        exception, value, ..
    } = kind
    {
        return Some((*exception, value.ty));
    }
    if let ExprKind::BadArity {
        term: Some(term), ..
    } = kind
    {
        return Some((MatchException::BadArity, *term));
    }
    if let ExprKind::BadFunction(value) = kind {
        return Some((MatchException::BadFunction, value.ty));
    }
    if let ExprKind::BadMap { value, .. } = kind {
        return Some((MatchException::BadMap, value.ty));
    }
    if let ExprKind::MapHasKey {
        bad_map: Some(term),
        ..
    }
    | ExprKind::MapSize {
        bad_map: Some(term),
        ..
    } = kind
    {
        return Some((MatchException::BadMap, *term));
    }
    if let ExprKind::MapPut {
        key,
        require_present: true,
        ..
    } = kind
    {
        return Some((MatchException::Key, key.ty));
    }
    let ExprKind::Case {
        subjects,
        exhaustive: false,
        failure,
        ..
    } = kind
    else {
        return None;
    };
    Some((failure.exception()?, subjects.first()?.ty))
}

fn match_exception_terms(kind: &ExprKind) -> impl Iterator<Item = (MatchException, Type)> + use<> {
    match kind {
        ExprKind::MapField {
            missing, bad_map, ..
        } => [
            missing
                .as_ref()
                .map(|failure| (MatchException::MapKey, failure.pair)),
            bad_map.map(|term| (MatchException::BadMap, term)),
        ],
        ExprKind::MapGetRequired {
            missing, bad_map, ..
        } => [
            missing.map(|term| (MatchException::MapLookup, term)),
            bad_map.map(|term| (MatchException::BadMap, term)),
        ],
        ExprKind::MapReplace(replacement) => [
            replacement.missing.map(|term| {
                let class = if replacement.origin == map_replacement::ReplacementOrigin::Syntax {
                    MatchException::Key
                } else {
                    MatchException::MapLookup
                };
                (class, term)
            }),
            replacement
                .bad_map
                .map(|term| (MatchException::BadMap, term)),
        ],
        _ => [match_exception_term(kind), None],
    }
    .into_iter()
    .flatten()
}

fn catch_subjects(
    shapes: &mut Shapes,
    id: &str,
    span: &Span,
    tag: &str,
    reason: Type,
) -> Vec<TypedExpr> {
    vec![
        TypedExpr {
            id: format!("{id}.kind"),
            span: span.clone(),
            ty: shapes.atom(tag),
            kind: ExprKind::Atom(tag.into()),
        },
        TypedExpr {
            id: format!("{id}.reason"),
            span: span.clone(),
            ty: reason,
            kind: ExprKind::TryReason,
        },
    ]
}

fn can_retain_exception_term(shapes: &Shapes, target: Target, ty: Type) -> bool {
    if target == Target::Native {
        !shapes.contains_foreign_handle(ty)
    } else {
        shapes.is_sendable(ty)
    }
}

fn flattened_elements(shapes: &Shapes, root: Type) -> CanonicalTypes {
    let mut elements = CanonicalTypes::default();
    let mut visited = BTreeSet::new();
    let mut pending = vec![root];
    while let Some(ty) = pending.pop() {
        if !visited.insert(ty.canonical_key()) {
            continue;
        }
        match shapes.get(ty) {
            Some(Shape::Union(members)) => pending.extend(members),
            Some(Shape::RecursiveList(leaf)) => pending.push(*leaf),
            _ => match shapes.list_element(ty) {
                Some(Some(item)) => pending.push(item),
                Some(None) => {}
                None => {
                    elements.insert(ty);
                }
            },
        }
    }
    elements
}

fn wraps_recursive_call(expr: &TypedExpr, target: &FunctionId, nested: bool) -> bool {
    match &expr.kind {
        ExprKind::Call(callee, _) => nested && callee == target,
        ExprKind::Case { clauses, .. } => clauses
            .iter()
            .any(|clause| wraps_recursive_call(&clause.body, target, nested)),
        ExprKind::Block(items) => items
            .last()
            .is_some_and(|expr| wraps_recursive_call(expr, target, nested)),
        ExprKind::List { items, tail } => {
            items
                .iter()
                .any(|item| wraps_recursive_call(item, target, true))
                || tail
                    .as_ref()
                    .is_some_and(|tail| wraps_recursive_call(tail, target, nested))
        }
        _ => false,
    }
}

fn is_actor_operation(id: &FunctionId) -> bool {
    match id.module.as_str() {
        "erlang" | "Kernel" => {
            (id.name == "exit" && id.arity == 2)
                || matches!(
                    id.name.as_str(),
                    "spawn"
                        | "spawn_link"
                        | "spawn_monitor"
                        | "spawn_opt"
                        | "hibernate"
                        | "send"
                        | "self"
                        | "make_ref"
                        | "is_process_alive"
                        | "register"
                        | "unregister"
                        | "whereis"
                        | "monitor"
                        | "demonitor"
                        | "link"
                        | "unlink"
                        | "process_flag"
                        | "send_after"
                        | "start_timer"
                        | "cancel_timer"
                        | "read_timer"
                )
        }
        _ if is_process_service(id) => true,
        // Both targets support process-local dictionary operations.
        "Process" => dictionary::DictOp::resolve("Process", &id.name, id.arity).is_none(),
        "Supervisor" | "gen_tcp" | "gen_udp" => true,
        "inet" => {
            TcpAdapter::resolve("inet", &id.name, id.arity).is_some()
                || InetAdapter::resolve(&id.name, id.arity).is_some()
                || SocketOptionsAdapter::resolve(&id.name, id.arity).is_some()
        }
        _ => false,
    }
}

/// Whether evaluating an expression can have no effect and cannot raise:
/// literals and variables, and lists and tuples of them.
fn effect_free(expr: &TypedExpr) -> bool {
    match &expr.kind {
        ExprKind::Atom(_)
        | ExprKind::Integer(_)
        | ExprKind::Binary(_)
        | ExprKind::Variable(_)
        | ExprKind::CaseValue { .. } => true,
        ExprKind::Tuple(items) => items.iter().all(effect_free),
        ExprKind::List { items, tail } => {
            items.iter().all(effect_free) && tail.as_deref().is_none_or(effect_free)
        }
        _ => false,
    }
}

fn decode_hex(encoded: &str) -> Option<Vec<u8>> {
    if !encoded.is_ascii() || !encoded.len().is_multiple_of(2) {
        return None;
    }
    (0..encoded.len())
        .step_by(2)
        .map(|offset| u8::from_str_radix(&encoded[offset..offset + 2], 16).ok())
        .collect()
}

pub fn puts_types(program: &Program) -> BTreeSet<(OutputChannel, Repr, bool)> {
    let mut types = BTreeSet::new();
    for function in program.functions.values() {
        function.body.walk(&mut |expr| {
            if let ExprKind::Puts(value, channel, newline) = &expr.kind {
                types.extend(
                    program
                        .shapes
                        .alternatives(&value.ty)
                        .iter()
                        .map(|ty| (*channel, program.shapes.repr(*ty), *newline)),
                );
            }
        });
    }
    types
}
