#[derive(Debug)]
#[allow(dead_code, reason = "each conversion reports only one kind of prefix")]
enum UnicodePrefix {
    Binary(Vec<u8>),
    Charlist(Vec<u8>),
}

#[derive(Debug)]
#[allow(dead_code, reason = "each program can fail in only some of these ways")]
enum RuntimeError {
    Io(std::io::Error),
    Arithmetic,
    /*exn:arithmetic variant*/
    SystemLimit,
    InvalidIntegerText,
    InvalidRadix,
    MathArgument(u8),
    InvalidChardata,
    NonemptyList,
    InvalidListLength,
    EmptyEnumeration,
    EnumerableAtom(&'static str),
    InvalidBinaryPart,
    SocketArgument,
    BinaryCopyCount,
    NonbinaryArgument,
    BinaryPartTypeAndPosition,
    NonAtomArgument,
    BitSizeType,
    TupleElementType,
    TupleElementIndex(bool),
    TupleSizeType,
    ArgumentRange(&'static str),
    ForeignArgument(usize, &'static str),
    ForeignCallbackResult(&'static str),
    ForeignCallbackThread,
    ForeignCallbackReentered,
    BitConstruction(usize, &'static str, String),
    ZeroWidthGenerator,
    UnicodeConversion {
        prefix: UnicodePrefix,
        message: String,
    },
    Raised(Vec<u8>),
    ExplicitRuntime(Vec<u8>),
    RaisedArgument(Vec<u8>),
    ExplicitArgument(Vec<u8>),
    Thrown(TransferReason),
    Exited(TransferReason),
    Source(Box<SourceFailure>),
    RegexCompile(i32, usize),
    RegexPattern(String, usize),
    RegexOptions,
    RegexLimit(String, &'static str),
    CaseClause(String),
    FunctionClause(&'static str),
    SourceFunctionClause(&'static FunctionClauseInfo, Option<ClauseReport>),
    TypedFunctionClause {
        function: &'static FunctionClauseInfo,
        arguments: Box<MatchExceptionTerm>,
        report: ArgumentsReport,
    },
    BadFunction(String),
    BadArity(Box<BadArityFailure>),
    UndefinedMfa {
        module: &'static str,
        function: &'static str,
        arity: usize,
    },
    Key(String),
    MapKey {
        key: &'static str,
        map: String,
        payload: Option<Box<MatchExceptionTerm>>,
        /// The map's keys in Map.keys/1 order when they are all atoms, for
        /// the hint of KeyError.blame/2.
        keys: Option<Box<[&'static str]>>,
    },
    MapLookup {
        key: String,
        map: String,
        map_is_valid: bool,
        explicit: bool,
        /// Raised by `:erlang.map_get/2`, which has its own stack frame.
        map_get: bool,
        payload: Option<Box<MatchExceptionTerm>>,
        hint: Option<(&'static str, Box<[&'static str]>)>,
    },
    /// A KeyError struct passed to erlang:error/1.
    KeyStruct(Box<KeyStructError>),
    /// Another exception struct passed to erlang:error/1.
    Exception(Box<RaisedException>),
    BadMap(String),
    Match(String),
    WithClause(String),
    TypedMatchException {
        class: &'static str,
        description: Option<&'static str>,
        term: Box<MatchExceptionTerm>,
    },
    TryClause(String),
    CondClause,
    InvalidBoolean,
    InvalidTimeout,
    ProcessArgument(&'static str),
    ProcessNoProc,
    InvalidTrapExit,
    ActorTerminated(String),
    ActorPanicked,
    ProcessRegistration(String, &'static str),
    BadBoolean(&'static str, String),
    TypedBadBoolean(&'static str, Box<MatchExceptionTerm>),
    // A built-in function's badarg with Elixir's argument lines, or none.
    BifArgument(&'static str),
    ComputedBifArgument(Vec<u8>),
    InvalidModule(String, &'static str, usize, Option<bool>),
    BadArgumentValue(String, Option<Box<MatchExceptionTerm>>),
    UnsupportedEtsMatchExpression,
    UnsupportedActorOption(&'static str),
    UnsupportedRuntimeInformation,
    UnsupportedStacktrace,
    UnsupportedUnicodeEncoding(&'static str),
    // erlang:error/1 with a reason Elixir does not convert: the inspected
    // term, or the term itself when a catch site needs it.
    Erlang(String),
    TypedErlang(Box<MatchExceptionTerm>),
    ErlangAtom {
        reason: &'static str,
        function: &'static FunctionClauseInfo,
    },
    IntegerInvariant,
    AtomWordInvariant,
}

#[derive(Debug)]
struct BadArityFailure {
    function: &'static str,
    arity: usize,
    count: usize,
    arguments: String,
    #[allow(dead_code, reason = "only programs that catch the failure read it")]
    term: Option<Box<MatchExceptionTerm>>,
}

#[derive(Debug)]
struct SourceFailure {
    cause: RuntimeError,
    origin: SourceFrame,
    /// Whether the frame of a built-in or library function is missing. The
    /// places are for reports and exit reasons, not for a handler.
    #[allow(dead_code, reason = "only programs that read a stacktrace use it")]
    partial: bool,
    /// Whether an error that was raised again came with error_info in the
    /// first frame, which its stack keeps.
    #[allow(dead_code, reason = "only programs that read a stacktrace use it")]
    error_info: bool,
    /// The frames of Elixir's library before the origin.
    library: &'static [SourceFrame],
    /// Whether the call was the last one of the origin and took its place.
    origin_replaced: bool,
    #[allow(dead_code, reason = "only programs that read a stacktrace use it")]
    origin_arguments: Option<Box<MatchExceptionTerm>>,
    #[allow(dead_code, reason = "only programs that read a stacktrace use it")]
    builtin: Option<BuiltinFrame>,
    callers: Vec<SourceFrame>,
}

#[derive(Debug)]
#[allow(dead_code, reason = "only programs that read a stacktrace use the frame")]
struct BuiltinFrame {
    module: &'static str,
    function: &'static str,
    error_info_module: &'static str,
    error_info_cause: Option<&'static str>,
    arguments: Box<MatchExceptionTerm>,
}

impl SourceFailure {
    /// Another error with the stack of this one, and the arguments in it.
    #[allow(dead_code, reason = "only programs that raise an error again use it")]
    fn raised_again(mut self, cause: RuntimeError) -> Self {
        self.error_info |= !self.partial && self.cause.has_exception_info();
        if let RuntimeError::TypedFunctionClause { arguments, .. } = std::mem::replace(&mut self.cause, cause) {
            self.origin_arguments = Some(arguments);
        }
        self
    }

    /// The frames after that of a built-in, the innermost first.
    #[allow(dead_code, reason = "only programs that read a stacktrace use it")]
    fn frames(&self) -> impl Iterator<Item = &SourceFrame> {
        self.library
            .iter()
            .chain(std::iter::once(&self.origin).skip(usize::from(self.origin_replaced)))
            .chain(&self.callers)
    }
}

#[derive(Clone, Copy, Debug)]
struct FunctionClauseInfo {
    module: &'static str,
    name: &'static str,
    arity: i64,
    formatted: &'static str,
}

// Holds the arguments of a call that no clause matched, and writes their text
// only for a report. Most of these errors are rescued and never printed.
struct ClauseReport(Box<dyn Fn() -> NativeClauseReport/*exn:clause thread*/>);

// Writes the report from the arguments that the error keeps for its stack.
/*exn:arguments report*/

impl std::fmt::Debug for ClauseReport {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("ClauseReport")
    }
}

struct NativeClauseReport {
    arguments: Box<[String]>,
    attempts: Box<[NativeClauseAttempt]>,
    total: usize,
}

struct NativeClauseAttempt {
    text: String,
    unexamined: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct SourceFrame {
    module: &'static str,
    function: &'static str,
    arity: i64,
    file: &'static str,
    line: i64,
    column: u32,
}

// Errors of the ets module, which OTP also tells apart by a cause.
const TABLE_MISSING: &str = "  * 1st argument: the table identifier does not refer to an existing ETS table\n";
const TABLE_ACCESS: &str = "  * 1st argument: the table identifier refers to an ETS table with insufficient access rights\n";
const TABLE_TYPE: &str = "  * 1st argument: not an atom or a table identifier\n";
const TABLE_KEY: &str = "  * 2nd argument: not a key that exists in the table\n";

const ARITHMETIC_ERROR_MESSAGE: &str = "bad argument in arithmetic expression";
const EMPTY_ENUMERATION_MESSAGE: &str = "empty error";
const DEFAULT_BACKTRACE_DEPTH: usize = 8;

impl From<std::io::Error> for RuntimeError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

impl RuntimeError {
    /// Gives an error without a place this one, which a handler cannot read.
    #[allow(dead_code, reason = "only a program that reports every place uses it")]
    fn placed(self, origin: SourceFrame) -> Self {
        if matches!(self, Self::Source(_)) || self.class().is_none() {
            return self;
        }
        Self::Source(Box::new(SourceFailure {
            cause: self,
            origin,
            partial: true,
            error_info: false,
            library: &[],
            origin_replaced: false,
            origin_arguments: None,
            builtin: None,
            callers: Vec::new(),
        }))
    }

    /// Gives the error of a library function its frames and the place of the
    /// call. The library raises its other errors, such as a missing clause,
    /// from other places.
    #[allow(dead_code, reason = "only a program that calls such a function uses it")]
    fn placed_library(
        self,
        library: &'static [SourceFrame],
        origin: SourceFrame,
        origin_replaced: bool,
    ) -> Self {
        let known = matches!(
            self,
            Self::RaisedArgument(_)
                | Self::EmptyEnumeration
                | Self::RegexCompile(..)
                | Self::RegexPattern(..)
                | Self::RegexLimit(..)
        );
        match self.placed(origin) {
            Self::Source(mut failure) if failure.partial => {
                failure.origin_replaced = origin_replaced;
                if known {
                    failure.partial = false;
                    failure.library = library;
                }
                Self::Source(failure)
            }
            error => error,
        }
    }

    fn with_source_frame(mut self, frame: SourceFrame) -> Self {
        /*exn:callers alone*/
        if let Self::Source(failure) = &mut self
            && failure.callers.len()
                + failure.library.len()
                + usize::from(!failure.origin_replaced)
                + usize::from(failure.builtin.is_some() || matches!(failure.cause, Self::MapLookup { map_get: true, .. }) /*exn:arithmetic frame*/)
                < DEFAULT_BACKTRACE_DEPTH
            && (failure.callers.last().unwrap_or(&failure.origin) != &frame
                || (failure.callers.is_empty() && failure.origin_replaced))
        {
            failure.callers.push(frame);
        }
        self
    }

    fn table_cause(&self) -> Option<&'static str> {
        Some(match self {
            Self::BifArgument(TABLE_MISSING) => "id",
            Self::BifArgument(TABLE_ACCESS) => "access",
            Self::BifArgument(TABLE_TYPE) => "type",
            Self::BifArgument(TABLE_KEY) => "badkey",
            _ => return None,
        })
    }

    // For a handler that still reads the stack, which does not have the
    // arguments of this call.
    fn without_report(mut self) -> Self {
        if let Self::Source(failure) = &mut self
            && let Self::SourceFunctionClause(_, report) = &mut failure.cause
        {
            *report = None;
        }
        self
    }

    fn source_error(&self) -> &Self {
        match self {
            Self::Source(failure) => &failure.cause,
            other => other,
        }
    }

    // Both catch :error and rescue ErlangError inspect the original
    // reason. The normalized exception class alone loses that distinction.
    // The match names every error: one without a reason passes a catch.
    fn raw_atom_reason(&self) -> Option<&'static str> {
        Some(match self.source_error() {
            Self::ErlangAtom { reason, .. } => reason,
            Self::Arithmetic/*exn:arithmetic pattern*/ => "badarith",
            Self::CondClause => "cond_clause",
            Self::InvalidTimeout => "timeout_value",
            Self::ProcessNoProc => "noproc",
            Self::SystemLimit => "system_limit",
            Self::NonAtomArgument | Self::MathArgument(..) | Self::TupleElementType
            | Self::TupleElementIndex(..) | Self::BifArgument(_) | Self::ComputedBifArgument(_) | Self::InvalidModule(..)
            | Self::BitSizeType | Self::TupleSizeType | Self::InvalidBinaryPart | Self::ArgumentRange(_)
            | Self::NonbinaryArgument | Self::BinaryPartTypeAndPosition
            | Self::NonemptyList | Self::InvalidListLength | Self::InvalidChardata
            | Self::InvalidIntegerText | Self::InvalidRadix | Self::BinaryCopyCount
            | Self::BitConstruction(..) | Self::InvalidBoolean | Self::RegexOptions
            | Self::SocketArgument | Self::ProcessArgument(_) | Self::ProcessRegistration(..)
            | Self::InvalidTrapExit => "badarg",
            Self::FunctionClause(_) | Self::SourceFunctionClause(..)
            | Self::TypedFunctionClause { .. } => "function_clause",
            Self::UndefinedMfa { .. } => "undef",
            Self::Source(failure) => return failure.cause.raw_atom_reason(),
            // The reason is a term, and has_raw_erlang_reason knows it.
            Self::BadArgumentValue(..) | Self::CaseClause(_) | Self::BadFunction(_)
            | Self::BadArity(_) | Self::Key(_) | Self::MapKey { .. } | Self::MapLookup { .. }
            | Self::BadMap(_) | Self::Match(_) | Self::WithClause(_) | Self::TryClause(_)
            | Self::TypedMatchException { .. } | Self::BadBoolean(..) | Self::TypedBadBoolean(..)
            | Self::Erlang(_) | Self::TypedErlang(_)
            // The reason is an exception.
            | Self::RaisedArgument(_) | Self::ExplicitArgument(_) | Self::Raised(_)
            | Self::ExplicitRuntime(_) | Self::KeyStruct(_) | Self::Exception(_)
            | Self::RegexLimit(..) | Self::RegexCompile(..)
            | Self::RegexPattern(..) | Self::EmptyEnumeration | Self::EnumerableAtom(_)
            | Self::UnicodeConversion { .. }
            // Not an error of Elixir.
            | Self::ZeroWidthGenerator | Self::ForeignArgument(..) | Self::ForeignCallbackResult(_)
            | Self::ForeignCallbackThread | Self::ForeignCallbackReentered | Self::Io(_)
            | Self::UnsupportedEtsMatchExpression | Self::UnsupportedActorOption(_)
            | Self::UnsupportedRuntimeInformation | Self::UnsupportedStacktrace
            | Self::UnsupportedUnicodeEncoding(_) | Self::IntegerInvariant
            | Self::AtomWordInvariant | Self::Thrown(_) | Self::Exited(_)
            | Self::ActorPanicked | Self::ActorTerminated(_) => return None,
        })
    }

    fn has_raw_erlang_reason(&self) -> bool {
        self.raw_atom_reason().is_some() || matches!(
            self.source_error(),
            Self::BadArgumentValue(..) | Self::CaseClause(_) | Self::BadFunction(_)
            | Self::BadArity(_) | Self::Key(_) | Self::MapKey { .. } | Self::MapLookup { .. }
            | Self::BadMap(_) | Self::Match(_) | Self::WithClause(_) | Self::TryClause(_)
            | Self::TypedMatchException { .. } | Self::BadBoolean(..) | Self::TypedBadBoolean(..)
            | Self::Erlang(_) | Self::TypedErlang(_)
        )
    }

    fn function_clause_info(&self) -> Option<FunctionClauseInfo> {
        match self.source_error() {
            Self::SourceFunctionClause(info, _)
            | Self::TypedFunctionClause { function: info, .. } => Some(**info),
            Self::ErlangAtom {
                reason: "function_clause",
                function,
            } => Some(**function),
            _ => None,
        }
    }

    fn normalize_atom(reason: &str, function: &'static FunctionClauseInfo) -> Option<Self> {
        Some(match reason {
            "badarg" => Self::BifArgument(""),
            "badarith" => Self::Arithmetic,
            "system_limit" => Self::SystemLimit,
            "cond_clause" => Self::CondClause,
            "undef" => Self::UndefinedMfa {
                module: function.module,
                function: function.name,
                arity: function.arity as usize,
            },
            "function_clause" => Self::SourceFunctionClause(function, None),
            _ => return None,
        })
    }

    fn undefined_function_info(&self) -> Option<(&'static str, &'static str, i64)> {
        match self.source_error() {
            Self::UndefinedMfa {
                module,
                function,
                arity,
            } => Some((module, function, *arity as i64)),
            Self::ErlangAtom {
                reason: "undef",
                function,
            } => Some((function.module, function.name, function.arity)),
            _ => None,
        }
    }

    // Display is also used for standalone stderr, where the caller
    // supplies the final newline. Exception messages and Logger frames
    // need the complete builtin diagnostic.
    fn argument_trailing_newline(&self) -> bool {
        matches!(self, Self::NonbinaryArgument | Self::BinaryPartTypeAndPosition
            | Self::InvalidIntegerText | Self::InvalidRadix | Self::BitSizeType)
    }

    fn argument_message(&self) -> Vec<u8> {
        let error = match self {
            Self::RaisedArgument(bytes) | Self::ExplicitArgument(bytes) => return bytes.clone(),
            Self::Source(failure) => return failure.cause.argument_message(),
            error => error,
        };
        let message = error.to_string();
        let mut message = message
            .strip_prefix("** (ArgumentError) ")
            .expect("argument error display has an exception prefix")
            .as_bytes()
            .to_vec();
        if error.argument_trailing_newline() {
            message.push(b'\n');
        }
        message
    }

    fn has_exception_info(&self) -> bool {
        match self {
            Self::Raised(_) | Self::EmptyEnumeration => true,
            Self::KeyStruct(error) => error.error_info,
            Self::Exception(error) => error.error_info,
            _ => false,
        }
    }

    fn class(&self) -> Option<&'static str> {
        Some(match self {
            Self::Arithmetic/*exn:arithmetic pattern*/ => "ArithmeticError",
            Self::SystemLimit | Self::RegexLimit(..) => "SystemLimitError",
            Self::InvalidIntegerText
            | Self::InvalidRadix
            | Self::MathArgument(_)
            | Self::InvalidChardata
            | Self::RaisedArgument(_)
            | Self::ExplicitArgument(_)
            | Self::NonemptyList
            | Self::InvalidListLength
            | Self::BifArgument(_)
            | Self::ComputedBifArgument(_)
            | Self::InvalidModule(..)
            | Self::BadArgumentValue(..)
            | Self::InvalidBinaryPart
            | Self::SocketArgument
            | Self::BinaryCopyCount
            | Self::NonbinaryArgument
            | Self::BinaryPartTypeAndPosition
            | Self::NonAtomArgument
            | Self::BitSizeType
            | Self::TupleElementType
            | Self::TupleElementIndex(_)
            | Self::TupleSizeType
            | Self::ArgumentRange(_)
            | Self::ForeignArgument(..)
            | Self::ForeignCallbackResult(_)
            | Self::ForeignCallbackThread
            | Self::ForeignCallbackReentered
            | Self::RegexOptions
            | Self::BitConstruction(..)
            | Self::ZeroWidthGenerator
            | Self::InvalidBoolean => "ArgumentError",
            Self::ProcessArgument(_) | Self::ProcessRegistration(..) | Self::InvalidTrapExit => {
                "ArgumentError"
            }
            Self::UnicodeConversion { .. } => "UnicodeConversionError",
            Self::EmptyEnumeration => "Enum.EmptyError",
            Self::EnumerableAtom(_) => "Protocol.UndefinedError",
            Self::Raised(_) | Self::ExplicitRuntime(_) => "RuntimeError",
            Self::RegexCompile(..) | Self::RegexPattern(..) => "Regex.CompileError",
            Self::CaseClause(_) => "CaseClauseError",
            Self::FunctionClause(_)
            | Self::SourceFunctionClause(..)
            | Self::TypedFunctionClause { .. } => "FunctionClauseError",
            Self::BadFunction(_) => "BadFunctionError",
            Self::BadArity(_) => "BadArityError",
            Self::UndefinedMfa { .. } => "UndefinedFunctionError",
            Self::Key(_) | Self::MapKey { .. } | Self::MapLookup { .. } | Self::KeyStruct(_) => "KeyError",
            Self::Exception(exception) => exception.module,
            Self::BadMap(_) => "BadMapError",
            Self::Match(_) => "MatchError",
            Self::WithClause(_) => "WithClauseError",
            Self::TypedMatchException { class, .. } => class,
            Self::TryClause(_) => "TryClauseError",
            Self::CondClause => "CondClauseError",
            Self::BadBoolean(..) | Self::TypedBadBoolean(..) => "BadBooleanError",
            Self::InvalidTimeout | Self::ProcessNoProc | Self::Erlang(_) | Self::TypedErlang(_) => {
                "ErlangError"
            }
            Self::ErlangAtom { reason, function } => {
                return Self::normalize_atom(reason, function)
                    .map_or(Some("ErlangError"), |error| error.class());
            }
            Self::Io(_)
            | Self::UnsupportedEtsMatchExpression
            | Self::UnsupportedActorOption(_)
            | Self::UnsupportedRuntimeInformation
            | Self::UnsupportedStacktrace
            | Self::UnsupportedUnicodeEncoding(_)
            | Self::IntegerInvariant
            | Self::AtomWordInvariant
            | Self::Thrown(_)
            | Self::Exited(_)
            | Self::ActorPanicked
            | Self::ActorTerminated(_) => return None,
            Self::Source(failure) => return failure.cause.class(),
        })
    }

    fn system_limit_message(&self) -> Vec<u8> {
        self.source_error()
            .to_string()
            .strip_prefix("** (SystemLimitError) ")
            .expect("system limit error display has an exception prefix")
            .as_bytes()
            .to_vec()
    }

    fn regex_compile_message(&self) -> Vec<u8> {
        self.to_string()
            .strip_prefix("** (Regex.CompileError) ")
            .expect("regex compile error display has an exception prefix")
            .as_bytes()
            .to_vec()
    }

    // `blame` marks the program's top-level report, where Elixir applies
    // Exception.blame/3; a crashed process's report does not.
    fn report(&self, include_source: bool, blame: bool) -> std::process::ExitCode {
        if let Self::Exited(reason) = self
            && let Some(status) = reason.exit_status()
        {
            return match status {
                Ok(status) => std::process::ExitCode::from(status),
                Err(status) => {
                    eprintln!(
                        "** (ArgumentError) shutdown exit status must be nonnegative, got {status}"
                    );
                    std::process::ExitCode::FAILURE
                }
            };
        }
        if blame
            && let Self::UndefinedMfa { module, function, arity } = self.source_error()
            && let Some(message) = missing_module_hint(module, function, *arity)
        {
            eprintln!("{message}");
        } else {
            /*exn:arithmetic report*/
        }
        // The report of the main program shows the supplied arguments.
        // Spawned processes use the terse report.
        if blame {
            match self.source_error() {
                Self::SourceFunctionClause(function, Some(report)) => report_function_attempts(function, &(report.0)()),
                Self::TypedFunctionClause { function, arguments, report } => report_function_attempts(function, &/*exn:arguments call*/),
                _ => {}
            }
        }
        if include_source && let Self::Source(failure) = self {
            // An empty line follows the arguments. Some texts lack it.
            if failure.cause.argument_trailing_newline() {
                eprintln!();
            }
            if let Self::MapLookup { key, map, map_get: true, .. } = &failure.cause {
                eprintln!("    :erlang.map_get({}, {})", plain_text(key), plain_text(map));
            }
            // The library frames precede the caller even when a tail call
            // replaced it. A reraise keeps the same prefix.
            for frame in failure.library {
                report_source_frame(frame, ELIXIR_FRAME_LABEL);
            }
            // The report of a process shows the arguments in the frame.
            let called = match &failure.cause {
                Self::SourceFunctionClause(_, Some(report)) if !blame => Some((report.0)()),
                Self::TypedFunctionClause { arguments, report, .. } if !blame => Some(/*exn:arguments call*/),
                _ => None,
            };
            if let Some(report) = called {
                let arguments = format!("({})", report.arguments.join(", "));
                eprintln!("{}", format_source_frame(&failure.origin, Some(arguments), ""));
            } else if let Self::SourceFunctionClause(function, Some(_)) = &failure.cause {
                eprintln!(
                    "    {}:{}: {}",
                    failure.origin.file, failure.origin.line, function.formatted
                );
            } else if !failure.origin_replaced {
                report_source_frame(&failure.origin, "");
            }
            for frame in &failure.callers {
                report_source_frame(frame, "");
            }
        }
        std::process::ExitCode::FAILURE
    }
}

fn exit_atom_text(atom: &str) -> String {
    match atom {
        "normal" | "shutdown" | "killed" => atom,
        "timeout" => "time out",
        "calling_self" => "process attempted to call itself",
        "noconnection" => "no connection",
        "noproc" => "no process: the process is not alive or there's no process currently associated with the given name, possibly because its application isn't started",
        _ => return inspect_atom(atom),
    }.to_owned()
}

// The version pinned by the locations in emit/library_frames.rs.
const ELIXIR_FRAME_LABEL: &str = "(elixir 1.20.5) ";

fn report_source_frame(frame: &SourceFrame, label: &str) {
    let mut line = format_source_frame(frame, None, label);
    line.push('\n');
    eprint!("{line}");
}

// Every line of a report comes from here, so it is put together in one buffer.
fn format_source_frame(frame: &SourceFrame, arguments: Option<String>, label: &str) -> String {
    use std::fmt::Write as _;

    let module = inspect_atom(frame.module);
    // The pinned BEAM names anonymous helpers `-parent/arity-fun-index-`.
    if let Some((parent, suffix)) = frame
        .function
        .strip_prefix('-')
        .and_then(|name| name.rsplit_once('/'))
        && let Some((arity, rest)) = suffix.split_once('-')
        && let Some(index) = rest.strip_prefix("fun-").and_then(|s| s.strip_suffix('-'))
        && !index.contains('-')
    {
        let parent = inspect_atom(parent);
        let parent = parent.strip_prefix(':').unwrap_or(&parent);
        let signature = arguments.unwrap_or_else(|| format!("/{}", frame.arity));
        return format!(
            "    {label}{}:{}: anonymous fn{signature} in {module}.{parent}/{arity}",
            frame.file, frame.line
        );
    }
    let name = inspect_atom(frame.function);
    let name = name.strip_prefix(':').unwrap_or(&name);
    let length = label.len() + frame.file.len() + module.len() + name.len();
    let mut line = String::with_capacity(length + 40);
    write!(line, "    {label}{}:{}: {module}.{name}", frame.file, frame.line).unwrap();
    match arguments {
        Some(arguments) => line.push_str(&arguments),
        None => write!(line, "/{}", frame.arity).unwrap(),
    }
    line
}

fn report_function_attempts(function: &FunctionClauseInfo, report: &NativeClauseReport) {
    if !report.arguments.is_empty() {
        eprintln!(
            "\n    The following arguments were given to {}:",
            function.formatted
        );
        for (index, value) in report.arguments.iter().enumerate() {
            eprintln!("\n        # {}\n        {value}", index + 1);
        }
        eprintln!();
    }
    if !report.attempts.is_empty() {
        eprintln!(
            "    Attempted function clauses (showing {} out of {}):\n",
            report.attempts.len(),
            report.total
        );
        for attempt in &report.attempts {
            eprintln!("        {}", attempt.text);
        }
        match report.total - report.attempts.len() {
            0 => {}
            1 => eprintln!("        ...\n        (1 clause not shown)"),
            count => eprintln!("        ...\n        ({count} clauses not shown)"),
        }
        if report.attempts.iter().any(|attempt| attempt.unexamined) {
            eprintln!("        Question marks indicate checks without a result.");
        }
        eprintln!();
    }
}

// A piece of the text of a guard, and for a check its result, if it has one.
type NativeGuardPart = (&'static str, Option<Option<bool>>);

fn format_function_attempt(
    definition: &str,
    name: &str,
    patterns: &[&str],
    pattern_matches: &[Option<bool>],
    guard_parts: &[NativeGuardPart],
) -> NativeClauseAttempt {
    fn mark(output: &mut String, text: &str, matched: Option<bool>) {
        let marker = match matched {
            Some(true) => '+',
            Some(false) => '-',
            None => '?',
        };
        output.push(marker);
        output.push_str(text);
        output.push(marker);
    }

    let mut line = format!("{definition} {name}(");
    for (index, (pattern, matched)) in patterns.iter().zip(pattern_matches).enumerate() {
        if index != 0 {
            line.push_str(", ");
        }
        mark(&mut line, pattern, *matched);
    }
    line.push(')');
    let mut unexamined = pattern_matches.contains(&None);
    for &(text, check) in guard_parts {
        if let Some(matched) = check {
            mark(&mut line, text, matched);
            unexamined |= matched.is_none();
        } else {
            line.push_str(text);
        }
    }
    NativeClauseAttempt {
        text: line,
        unexamined,
    }
}

impl std::fmt::Display for RuntimeError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(error) => error.fmt(formatter),
            Self::Source(failure) => failure.cause.fmt(formatter),
            Self::Arithmetic/*exn:arithmetic pattern*/ => {
                write!(formatter, "** (ArithmeticError) {ARITHMETIC_ERROR_MESSAGE}")
            }
            Self::SystemLimit => {
                formatter.write_str("** (SystemLimitError) a system limit has been reached")
            }
            Self::InvalidIntegerText => formatter.write_str(
                "** (ArgumentError) errors were found at the given arguments:\n\n  * 1st argument: not a textual representation of an integer",
            ),
            Self::InvalidRadix => formatter.write_str(
                "** (ArgumentError) errors were found at the given arguments:\n\n  * 2nd argument: not an integer in the range 2 through 36",
            ),
            Self::MathArgument(arguments) => {
                formatter.write_str("** (ArgumentError) errors were found at the given arguments:\n\n")?;
                if arguments & 1 != 0 {
                    writeln!(formatter, "  * 1st argument: not a number")?;
                }
                if arguments & 2 != 0 {
                    writeln!(formatter, "  * 2nd argument: not a number")?;
                }
                Ok(())
            }
            Self::InvalidChardata | Self::InvalidBinaryPart | Self::SocketArgument | Self::BinaryCopyCount => formatter.write_str("** (ArgumentError) argument error"),
            Self::NonemptyList => formatter.write_str("** (ArgumentError) errors were found at the given arguments:\n\n  * 1st argument: not a nonempty list\n"),
            Self::InvalidListLength => formatter.write_str("** (ArgumentError) errors were found at the given arguments:\n\n  * 1st argument: not a list\n"),
            Self::EmptyEnumeration => write!(formatter, "** (Enum.EmptyError) {EMPTY_ENUMERATION_MESSAGE}"),
            Self::EnumerableAtom(value) => write!(formatter,
                "** (Protocol.UndefinedError) protocol Enumerable not implemented for Atom\n\nGot value:\n\n    {}\n",
                inspect_atom(value)
            ),
            Self::NonbinaryArgument | Self::BinaryPartTypeAndPosition => {
                formatter.write_str("** (ArgumentError) errors were found at the given arguments:\n\n  * 1st argument: not a binary")?;
                if matches!(self, Self::BinaryPartTypeAndPosition) {
                    formatter.write_str("\n  * 2nd argument: out of range")?;
                }
                Ok(())
            }
            Self::NonAtomArgument => formatter.write_str("** (ArgumentError) errors were found at the given arguments:\n\n  * 1st argument: not an atom\n"),
            Self::BitSizeType => formatter.write_str("** (ArgumentError) errors were found at the given arguments:\n\n  * 1st argument: not a bitstring"),
            Self::TupleElementType => formatter.write_str("** (ArgumentError) errors were found at the given arguments:\n\n  * 2nd argument: not a tuple\n"),
            Self::TupleElementIndex(non_tuple) => {
                formatter.write_str("** (ArgumentError) errors were found at the given arguments:\n\n  * 1st argument: out of range\n")?;
                if *non_tuple {
                    formatter.write_str("  * 2nd argument: not a tuple\n")?;
                }
                Ok(())
            }
            Self::TupleSizeType => formatter.write_str("** (ArgumentError) errors were found at the given arguments:\n\n  * 1st argument: not a tuple\n"),
            Self::ArgumentRange(argument) => write!(formatter,
                "** (ArgumentError) errors were found at the given arguments:\n\n  * {argument} argument: out of range\n"
            ),
            Self::ForeignArgument(index, ty) => write!(formatter, "** (ArgumentError) C argument {index} does not fit {ty}"),
            Self::ForeignCallbackResult(ty) => write!(formatter, "** (ArgumentError) C callback result does not fit {ty}"),
            Self::ForeignCallbackThread => formatter.write_str("** (ArgumentError) C callback ran on a different thread"),
            Self::ForeignCallbackReentered => formatter.write_str("** (ArgumentError) C callback reentered its own context"),
            Self::BitConstruction(segment, kind, detail) => write!(formatter,
                "** (ArgumentError) construction of binary failed: segment {segment} of type '{kind}': {detail}"
            ),
            Self::ZeroWidthGenerator => formatter.write_str(
                "** (ArgumentError) native binary generator matched a zero-width frame",
            ),
            Self::UnicodeConversion { message, .. } => {
                write!(formatter, "** (UnicodeConversionError) {message}")
            }
            Self::Raised(bytes)
            | Self::ExplicitRuntime(bytes)
            | Self::RaisedArgument(bytes)
            | Self::ExplicitArgument(bytes) => {
                let class = self.class().expect("raised exceptions have a class");
                match std::str::from_utf8(bytes) {
                    Ok(message) => write!(formatter, "** ({class}) {message}"),
                    Err(_) => write!(formatter, "** ({class}) {}", inspect_binary(bytes)),
                }
            }
            Self::Thrown(reason) => write!(formatter, "** (throw) {reason:?}"),
            Self::Exited(reason) => write!(formatter, "** (exit) {}", reason.exit_text()),
            Self::RegexCompile(code, offset) => write!(formatter, "** (Regex.CompileError) PCRE2 error {code} at byte {offset}"),
            Self::RegexPattern(message, offset) => write!(formatter, "** (Regex.CompileError) {message} at position {offset}"),
            Self::RegexOptions => formatter.write_str("** (ArgumentError) errors were found at the given arguments:\n\n  * 3rd argument: invalid options"),
            Self::RegexLimit(pattern, limit) => write!(formatter, "** (SystemLimitError) regex {pattern} could not complete the match because it reached :{limit}, see the \"Match limits\" section in the Regex docs"),
            Self::CaseClause(value) => write!(formatter, "** (CaseClauseError) {}", match_exception_message("no case clause matching:", value)),
            Self::FunctionClause(function)
            | Self::SourceFunctionClause(FunctionClauseInfo { formatted: function, .. }, _)
            | Self::TypedFunctionClause { function: FunctionClauseInfo { formatted: function, .. }, .. } => write!(
                formatter,
                "** (FunctionClauseError) no function clause matching in {function}"
            ),
            Self::Key(key) => write!(formatter, "** (KeyError) {}", key_error_message(key)),
            Self::MapKey { key, map, .. } => {
                write!(formatter, "** (KeyError) {}", key_error_message_in(&inspect_atom(key), map))
            }
            Self::MapLookup { key, map, map_is_valid, .. } => {
                write!(formatter, "** (KeyError) {}", key_error_message_in(key, map))?;
                if !map_is_valid {
                    formatter.write_str("\n\nIf you are using the dot syntax, such as map.field, make sure the left-hand side of the dot is a map")?;
                }
                Ok(())
            }
            Self::KeyStruct(error) => error.fmt_banner(formatter),
            Self::Exception(exception) => exception.fmt_banner(formatter),
            Self::BadMap(term) => write!(formatter, "** (BadMapError) {}", bad_map_message(term)),
            Self::Match(value) => write!(formatter, "** (MatchError) {}", match_exception_message("no match of right hand side value:", value)),
            Self::WithClause(value) => write!(formatter, "** (WithClauseError) {}", match_exception_message("no with clause matching:", value)),
            Self::TypedMatchException { class, description, term } => {
                let term = format!("{term:?}");
                let message = match (*class, description) {
                    ("BadMapError", _) => bad_map_message(&term),
                    ("BadFunctionError", _) => bad_function_message(&term),
                    (_, Some(description)) => match_exception_message(description, &term),
                    (_, None) => key_error_message(&term),
                };
                write!(formatter, "** ({class}) {message}")
            }
            Self::TryClause(value) => write!(formatter, "** (TryClauseError) {}", match_exception_message("no try clause matching:", value)),
            Self::CondClause => write!(formatter, "** (CondClauseError) {COND_CLAUSE_MESSAGE}"),
            Self::InvalidBoolean => formatter.write_str("** (ArgumentError) argument error"),
            Self::InvalidTimeout => formatter.write_str("** (ErlangError) Erlang error: :timeout_value"),
            Self::ProcessArgument(detail) => write!(formatter, "** (ArgumentError) errors were found at the given arguments:\n\n  * 1st argument: {detail}\n"),
            Self::ProcessNoProc => formatter.write_str("** (ErlangError) Erlang error: :noproc:\n\n  * 1st argument: the pid does not refer to an existing process\n"),
            Self::InvalidTrapExit => formatter.write_str("** (ArgumentError) errors were found at the given arguments:\n\n  * 2nd argument: invalid value for this process flag\n"),
            Self::ActorTerminated(reason) => write!(formatter, "** (exit) {reason}"),
            Self::ActorPanicked => formatter.write_str("actor application root panicked"),
            Self::BadFunction(value) => write!(formatter, "** (BadFunctionError) {}", bad_function_message(value)),
            Self::UndefinedMfa { module, function, arity } => write!(
                formatter,
                "** (UndefinedFunctionError) {}",
                undefined_function_message(module, function, &arity.to_string(), "nil"),
            ),
            Self::BadArity(error) => {
                let BadArityFailure { function, arity, count, arguments, .. } = error.as_ref();
                write!(formatter, "** (BadArityError) {function} with arity {arity} called with ")?;
                match count {
                    0 => formatter.write_str("no arguments"),
                    1 => write!(formatter, "1 argument ({arguments})"),
                    count => write!(formatter, "{count} arguments ({arguments})"),
                }
            }
            Self::ProcessRegistration(pid, name) => write!(
                formatter,
                "** (ArgumentError) could not register {pid} with name {} because it is not alive, the name is already taken, or it has already been given another name",
                inspect_atom(name),
            ),
            Self::BadBoolean(operation, value) => write!(formatter, "** (BadBooleanError) {}", bad_boolean_message(operation, value)),
            Self::TypedBadBoolean(operation, value) => write!(formatter, "** (BadBooleanError) {}", bad_boolean_message(operation, &format!("{value:?}"))),
            Self::BifArgument("") => formatter.write_str("** (ArgumentError) argument error"),
            Self::BadArgumentValue(value, _) => {
                write!(formatter, "** (ArgumentError) argument error: {value}")
            }
            Self::BifArgument(details) => write!(formatter, "** (ArgumentError) errors were found at the given arguments:\n\n{details}"),
            Self::InvalidModule(_, function, _, Some(callable)) => {
                write!(formatter, "** (ArgumentError) you attempted to apply a function named {} on a map/struct. If you are using Kernel.apply/3, make sure the module is an atom. ", inspect_atom(function))?;
                if *callable {
                    write!(formatter, "If you are trying to invoke an anonymous function in a map/struct, add a dot between the function name and the parenthesis: map.{function}.()")
                } else {
                    write!(formatter, "If you are using the dot syntax, ensure there are no parentheses after the field name, such as map.{function}")
                }
            }
            Self::InvalidModule(value, _, 1.., None) => write!(
                formatter,
                "** (ArgumentError) you attempted to apply a function on {value}. Modules (the first argument of apply) must always be an atom",
            ),
            Self::InvalidModule(value, function, 0, None) => write!(
                formatter,
                "** (ArgumentError) you attempted to apply a function named {} on {value}. If you are using Kernel.apply/3, make sure the module is an atom. If you are using the dot syntax, such as module.function(), make sure the left-hand side of the dot is an atom representing a module",
                inspect_atom(function),
            ),
            Self::ComputedBifArgument(details) if details.is_empty() =>
                formatter.write_str("** (ArgumentError) argument error"),
            Self::ComputedBifArgument(details) => write!(
                formatter,
                "** (ArgumentError) errors were found at the given arguments:\n\n{}",
                String::from_utf8_lossy(details),
            ),
            Self::UnsupportedEtsMatchExpression => formatter.write_str("error[EXN-UNSUPPORTED]: ETS match specification expression is outside the supported native subset"),
            Self::UnsupportedActorOption(detail) => write!(formatter, "error[EXN-ACTOR-UNSUPPORTED]: {detail}"),
            Self::UnsupportedRuntimeInformation => formatter.write_str("error[EXN-ERTS-UNSUPPORTED]: system information item has no native adapter"),
            Self::UnsupportedStacktrace => formatter.write_str("error[EXN-ERTS-UNSUPPORTED]: failure has no native source stacktrace"),
            Self::UnsupportedUnicodeEncoding(encoding) => write!(formatter, "error[EXN-UNICODE-UNSUPPORTED]: native conversion for :{encoding} is unavailable"),
            Self::Erlang(reason) => write!(formatter, "** (ErlangError) Erlang error: {reason}"),
            Self::TypedErlang(reason) => write!(formatter, "** (ErlangError) Erlang error: {reason:?}"),
            Self::ErlangAtom { reason, function } => match Self::normalize_atom(reason, function) {
                Some(error) => std::fmt::Display::fmt(&error, formatter),
                None => write!(formatter, "** (ErlangError) Erlang error: {}", inspect_atom(reason)),
            },
            Self::IntegerInvariant => {
                formatter.write_str("error[EXN-INTERNAL]: invalid integer constant or range proof")
            }
            Self::AtomWordInvariant => {
                formatter.write_str("error[EXN-INTERNAL]: word sigil escaped its inferred atom domain")
            }
        }
    }
}

fn key_error_message(key: &str) -> String {
    format!("key {} not found", plain_text(key))
}

fn key_error_message_in(key: &str, term: &str) -> String {
    let message = key_error_message(key);
    if term == "nil" {
        return message;
    }
    match_exception_message(&format!("{message} in:"), term)
}

fn bad_function_message(term: &str) -> String {
    format!("expected a function, got: {}", plain_text(term))
}

fn bad_map_message(term: &str) -> String {
    match_exception_message("expected a map, got:", term)
}

const COND_CLAUSE_MESSAGE: &str = "no cond clause evaluated to a truthy value";

fn bad_boolean_message(operator: &str, term: &str) -> String {
    let operator = if operator == "nil" { "" } else { operator };
    match_exception_message(&format!("expected a boolean on left-side of \"{operator}\", got:"), term)
}

fn match_exception_message(description: &str, term: &str) -> String {
    format!("{description}\n\n    {}\n", message_term(term))
}

fn inspect_sequence(open: &str, close: &str, values: impl IntoIterator<Item = String>) -> String {
    inspect_sequence_with_limit(open, close, values, 200)
}

fn inspect_sequence_with_limit(
    open: &str,
    close: &str,
    values: impl IntoIterator<Item = String>,
    limit: usize,
) -> String {
    let mut values = values.into_iter();
    let mut parts: Vec<_> = values.by_ref().take(limit).collect();
    if values.next().is_some() {
        parts.push("...".into());
    }
    format!("{open}{}{close}", parts.join(", "))
}

fn quoted_text(text: &str) -> String {
    quote_bytes(text.as_bytes(), usize::MAX)
}

fn utf8_items(bytes: &[u8]) -> impl Iterator<Item = Result<char, u8>> + '_ {
    bytes.utf8_chunks().flat_map(|chunk| {
        chunk
            .valid()
            .chars()
            .map(Ok)
            .chain(chunk.invalid().iter().copied().map(Err))
    })
}

fn quote_bytes(bytes: &[u8], limit: usize) -> String {
    use std::fmt::Write as _;

    let mut result = String::from("\"");
    let mut items = utf8_items(bytes).peekable();
    for _ in 0..limit {
        let Some(item) = items.next() else {
            break;
        };
        let ch = match item {
            Ok(ch) => ch,
            Err(byte) => {
                write!(result, "\\x{byte:02X}").unwrap();
                continue;
            }
        };
        let escape = match ch {
            '\u{7}' => "\\a",
            '\u{8}' => "\\b",
            '\t' => "\\t",
            '\n' => "\\n",
            '\u{b}' => "\\v",
            '\u{c}' => "\\f",
            '\r' => "\\r",
            '\u{1b}' => "\\e",
            '\u{7f}' => "\\d",
            '"' => "\\\"",
            '\\' => "\\\\",
            '#' if items.peek() == Some(&Ok('{')) => {
                items.next();
                "\\#{"
            }
            ch => {
                escape_identifier_codepoint(&mut result, ch);
                continue;
            }
        };
        result.push_str(escape);
    }
    result.push('"');
    if items.peek().is_some() {
        result.push_str(" <> ...");
    }
    result
}

fn escape_identifier_codepoint(output: &mut String, ch: char) {
    use std::fmt::Write as _;
    match ch {
        '\0' => output.push_str("\\0"),
        '\u{a0}'
        | '\u{34f}'
        | '\u{61c}'
        | '\u{2000}'..='\u{200f}'
        | '\u{2028}'..='\u{202e}'
        | '\u{205f}'..='\u{2064}'
        | '\u{2066}'..='\u{2069}'
        | '\u{feff}'
        | '\u{fff9}'..='\u{fffc}' => write!(output, "\\u{:04X}", u32::from(ch)).unwrap(),
        ch if ch >= ' ' && ch != '\u{7f}' && printable_codepoint(ch) => output.push(ch),
        ch if ch <= '\u{ff}' => write!(output, "\\x{:02X}", u32::from(ch)).unwrap(),
        ch => write!(output, "\\x{{{:04X}}}", u32::from(ch)).unwrap(),
    }
}

fn escape_regex_sigil(source: &[u8]) -> String {
    use std::fmt::Write as _;

    let mut normalized = Vec::with_capacity(source.len());
    let mut rest = source;
    while let [byte, tail @ ..] = rest {
        match rest {
            [b'\\', b'\\', tail @ ..] => {
                normalized.extend_from_slice(b"\\\\");
                rest = tail;
            }
            [b'\\', b'/', ..] | [b'\\', b'#', b'{', ..] => rest = tail,
            _ => {
                normalized.push(*byte);
                rest = tail;
            }
        }
    }
    let mut escaped = String::with_capacity(normalized.len());
    let mut chars = utf8_items(&normalized).peekable();
    while let Some(item) = chars.next() {
        match item {
            Ok('/') => escaped.push_str("\\/"),
            Ok('#') if chars.peek() == Some(&Ok('{')) => escaped.push_str("\\#"),
            Ok('\u{7}') => escaped.push_str("\\a"),
            Ok('\u{b}') => escaped.push_str("\\v"),
            Ok('\u{c}') => escaped.push_str("\\f"),
            Ok('\n') => escaped.push_str("\\n"),
            Ok('\r') => escaped.push_str("\\r"),
            Ok('\t') => escaped.push_str("\\t"),
            Ok(character) => escape_identifier_codepoint(&mut escaped, character),
            Err(byte) => write!(escaped, "\\x{byte:02X}").unwrap(),
        }
    }
    escaped
}

fn printable_byte(byte: u8) -> bool {
    matches!(byte, 7..=13 | 27 | 32..=127)
}

fn printable_codepoint(ch: char) -> bool {
    matches!(ch,
        '\u{7}'..='\u{d}' | '\u{1b}' | ' '..='\u{7f}'
        | '\u{a0}'..='\u{d7ff}' | '\u{e000}'..='\u{fffd}' | '\u{10000}'..='\u{10ffff}'
    )
}

fn inspect_binary(bytes: &[u8]) -> String {
    inspect_binary_with_limit(bytes, &mut 200, 4096)
}

fn printable_prefix(bytes: &[u8], limit: usize) -> &[u8] {
    // Four bytes per escaped item and one extra code point for lookahead.
    let bound = limit.saturating_add(1).saturating_mul(4);
    &bytes[..bytes.len().min(bound)]
}

fn inspect_binary_with_limit(bytes: &[u8], limit: &mut usize, printable_limit: usize) -> String {
    let prefix = printable_prefix(bytes, printable_limit);
    if utf8_items(prefix)
        .take(printable_limit)
        .all(|item| item.is_ok_and(printable_codepoint))
    {
        quote_bytes(prefix, printable_limit)
    } else {
        let displayed =
            inspect_sequence_with_limit("<<", ">>", bytes.iter().map(u8::to_string), *limit);
        *limit = limit.saturating_sub(bytes.len());
        displayed
    }
}

fn inspect_charlist(bytes: impl Iterator<Item = Option<u8>>) -> Option<String> {
    let bytes = bytes
        .map(|byte| byte.filter(|byte| printable_byte(*byte)))
        .collect::<Option<Vec<_>>>()?;
    if bytes.is_empty() {
        return None;
    }
    let text = std::str::from_utf8(&bytes).expect("printable charlist uses ASCII");
    Some(format!("~c{}", quoted_text(text)))
}

fn keyword_label(atom: &str) -> Option<&str> {
    (!atom.starts_with("Elixir.")).then_some(atom)
}

fn inspect_map<'a, K: 'a, V: 'a>(
    map: impl Iterator<Item = (&'a K, &'a V)>,
    keyword: impl Fn(&'a K) -> Option<&'a str>,
    key_text: impl Fn(&K) -> String,
    value_text: impl Fn(&V) -> String,
) -> String {
    let entries: Vec<_> = map.collect();
    let use_keywords = entries.iter().all(|(key, _)| keyword(key).is_some());
    inspect_sequence(
        "%{",
        "}",
        entries.into_iter().map(|(key, value)| {
            if use_keywords {
                let label = atom_key(keyword(key).expect("all keys have keyword labels"));
                format!("{label}: {}", value_text(value))
            } else {
                format!("{} => {}", key_text(key), value_text(value))
            }
        }),
    )
}
