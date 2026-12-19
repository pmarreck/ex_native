//! Native adapters can call helper functions written in Elixir. Compile
//! the selected sources and their dependencies once per program.
use super::{Compilation, References, lower};
use crate::analysis::{Adapter, FunctionId, ListOperation};

macro_rules! sources {
    ($($kind:ident => $stem:literal),+ $(,)?) => {
        #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
        pub(super) enum Helper { $($kind),+ }
        impl Helper {
            fn source(self) -> (&'static str, &'static str) {
                match self {
                    $(Self::$kind => (
                        concat!("frontend/native_helpers/", $stem, ".ex"),
                        include_str!(concat!("../../../../frontend/native_helpers/", $stem, ".ex")),
                    )),+
                }
            }
        }
    };
}

sources! {
    BinaryDevice => "binary_device",
    IoLib => "io_lib_printable",
    IoScan => "io_lib_scan",
    IoWarning => "io_warning",
    MacroAtom => "macro_atom",
    StringIo => "string_io",
    Output => "standard_output",
    BinaryInput => "standard_binary_input",
    IoStream => "io_stream",
    PublicFile => "file_open",
    FileStream => "file_stream",
    Cooked => "cooked_file",
    RegexImport => "regex_import",
    Input => "standard_input",
    BadArity => "bad_arity_error",
    Calendar => "datetime",
    Task => "task",
    ServerReport => "gen_server_report",
    Registry => "registry",
    RegistryStartup => "registry_startup",
    RegistryLock => "registry_lock",
    FunctionClause => "function_clause_error",
    ExceptionText => "exception_text",
    Ansi => "io_ansi_sequences",
    Formatter => "logger_formatter",
    FormatterConfig => "logger_formatter_configuration",
    FormatPattern => "logger_format_pattern",
    FormatterMetadata => "logger_formatter_metadata",
    Logger => "logger_metadata",
    LoggerEvents => "logger_events",
    LoggerUtils => "logger_utils",
    LoggerTranslator => "logger_translator",
    LoggerReports => "logger_reports",
    LoggerFilters => "logger_filters",
    LoggerStandard => "logger_standard_handler",
    LoggerDevice => "logger_standard_device",
    Date => "date",
    Time => "time",
    Naive => "naive_datetime",
    Iso => "calendar_iso_days",
    IsoShift => "calendar_iso_shift",
    IsoText => "calendar_iso_text",
    IsoIodata => "calendar_iso_iodata",
    Unix => "calendar_unix",
    Strftime => "calendar_strftime",
    Duration => "calendar_duration",
    Range => "calendar_date_range",
    Zoned => "calendar_zoned_construction",
    File => "file",
    FileError => "file_error",
    Chardata => "io_chardata",
    FileWrite => "file_write",
    ErlangBinary => "erlang_binary",
    ErlangCalendar => "erlang_calendar",
    ErlangTrees => "erlang_gb_trees",
    ErlangSets => "erlang_sets",
    StringUnicode => "string_unicode",
    SystemTime => "system_time",
    SystemLookup => "system",
    Path => "path",
    Filename => "filename_absolute",
    FileInfo => "file_info",
    StringCase => "string_case",
    StringEdges => "string_edges",
    StringReplace => "string_replace",
    StringSplitter => "string_splitter",
    ErlangString => "erlang_string",
    MapIterator => "erlang_map_iterator",
    Struct => "kernel_struct",
    OptionArgv => "option_parser_argv",
    OptionErrors => "option_parser_errors",
    OptionSimilarity => "option_parser_similarity",
    OptionProtocol => "option_parser_protocol_error",
    Unicode => "unicode_error",
    Consumers => "enum_consumers",
    Finite => "enum_finite",
    Ordering => "enum_ordering",
    Extrema => "enum_extrema",
    Indexing => "enum_indexing",
    Random => "enum_random",
    Slide => "enum_slide",
    Take => "enum_take",
    StreamTake => "stream_take",
    Sources => "stream_sources",
    Timers => "stream_cycle_timers",
    Transform => "stream_transform",
    Chunks => "stream_chunks",
    ZipPair => "stream_zip_pair",
    ZipGroup => "stream_zip_group",
    Access => "access",
    Paths => "kernel_paths",
    MapSet => "map_set",
    Into => "collection_into",
}

pub(super) fn unicode(module: &str, name: &str, arity: usize) -> bool {
    matches!(
        (module, name, arity),
        ("Elixir.List", "to_charlist" | "to_string", 1)
            | ("Elixir.String" | "Elixir.List.Chars", "to_charlist", 1)
            | ("Elixir.UnicodeConversionError", "exception", 1)
    )
}

// Query the same adapter registry as the analyzer. A helper can in turn
// call a public API or another helper directly.
pub(super) fn request(refs: &mut References, module: &str, name: &str, arity: usize) {
    use Helper::*;
    match (module, name) {
        (_, "behaviour_info") if arity == 1 => {
            refs.behaviour_queries.insert(module.to_owned());
            return;
        }
        ("gen_server", name)
            if matches!(
                (name, arity),
                ("send_request", 2 | 4)
                    | (
                        "wait_response" | "receive_response" | "check_response",
                        2 | 3
                    )
            ) =>
        {
            refs.helpers.insert(ServerReport);
            return;
        }
        ("gen_server", name)
            if matches!(
                (name, arity),
                ("reqids_new", 0) | ("reqids_size" | "reqids_to_list", 1) | ("reqids_add", 3)
            ) =>
        {
            refs.helpers.insert(ServerReport);
            return;
        }
        ("Elixir.GenServer" | "gen_server", "abcast") if matches!(arity, 2 | 3) => {
            refs.helpers.insert(ServerReport);
            return;
        }
        ("Elixir.GenServer", "format_report" | "whereis") if arity == 1 => {
            refs.helpers.insert(ServerReport);
            return;
        }
        ("Elixir.Logger.Utils", "translator") if arity == 2 => {
            refs.helpers.extend([LoggerUtils, LoggerTranslator]);
            return;
        }
        ("Elixir.IO", "warn") if arity == 2 => {
            refs.helpers.extend([BinaryDevice, IoWarning]);
            return;
        }
        ("Elixir.Macro", "inspect_atom") if arity == 2 => {
            refs.helpers.insert(MacroAtom);
            return;
        }
        ("Elixir.Registry", "lock") if arity == 3 => {
            refs.helpers.extend([Registry, RegistryLock]);
            return;
        }
        (
            "Elixir.IO",
            "binread" | "binwrite" | "gets" | "getn" | "get_password" | "read" | "stream"
            | "binstream",
        )
        | ("io", "get_chars" | "get_line" | "getopts" | "setopts" | "get_password")
        | ("file", "read" | "read_line" | "write") => {
            refs.helpers
                .extend([BinaryDevice, BinaryInput, Input, Output]);
            if matches!(name, "stream" | "binstream") {
                refs.helpers.insert(IoStream);
            }
            return;
        }
        ("Elixir.File", "open" | "open!" | "close" | "stream!") => {
            refs.helpers.extend([
                PublicFile,
                Cooked,
                FileError,
                Chardata,
                BinaryDevice,
                Input,
                Output,
            ]);
            if name == "stream!" {
                refs.helpers.extend([FileStream, IoStream]);
            }
            return;
        }
        ("file", "open" | "close") | ("Elixir.ExNative.Native.CookedFile", _) => {
            refs.helpers.insert(Cooked);
            return;
        }
        ("Elixir.Regex", "import") => {
            refs.helpers.insert(RegexImport);
            return;
        }
        (
            "Elixir.Path",
            "absname" | "expand" | "relative_to" | "relative_to_cwd" | "wildcard" | "safe_relative",
        )
        | ("filelib", "wildcard" | "safe_relative_path") => {
            refs.helpers
                .extend([Path, Filename, FileError, File, Unicode]);
            return;
        }
        ("filename", "absname") => {
            refs.helpers.insert(Filename);
            return;
        }
        ("maps", "iterator" | "next" | "foreach" | "filtermap" | "filter" | "fold" | "map") => {
            refs.helpers.insert(MapIterator);
            return;
        }
        ("string", "next_codepoint" | "next_grapheme" | "slice") => {
            refs.helpers.insert(ErlangString);
            return;
        }
        (
            "Elixir.String",
            "replace_leading" | "replace_trailing" | "pad_leading" | "pad_trailing",
        ) => {
            refs.helpers.insert(StringEdges);
            return;
        }
        ("Elixir.Kernel", "struct!" | "struct") => {
            refs.helpers.insert(Struct);
            return;
        }
        ("Elixir.IO", "puts" | "write") if arity == 2 => {
            refs.helpers.extend([BinaryDevice, Output]);
            return;
        }
        ("Elixir.ExNative.Native.FileWrite", _) => {
            refs.helpers.insert(FileWrite);
            return;
        }
        (
            "Elixir.File.Error"
            | "Elixir.File.CopyError"
            | "Elixir.File.LinkError"
            | "Elixir.File.RenameError",
            "message",
        )
        | ("file", "format_error") => {
            refs.helpers.insert(FileError);
            return;
        }
        ("Elixir.OptionParser", "to_argv") => {
            refs.helpers.insert(OptionProtocol);
            return;
        }
        ("Elixir.ExNative.Native.OptionParserErrors", _) => {
            refs.helpers.insert(OptionErrors);
            return;
        }
        ("Elixir.ExNative.Native.OptionParserArgv", _) => {
            refs.helpers.insert(OptionArgv);
            return;
        }
        ("Elixir.ExNative.Native.OptionParserSimilarity", _) => {
            refs.helpers.insert(OptionSimilarity);
            return;
        }
        _ => {}
    }
    if module == "Elixir.ExNative.Native.EnumConsumers" {
        refs.helpers.insert(Consumers);
        return;
    }
    let id = FunctionId::new(super::module_name(module), name, arity);
    let Some(adapter) = id.adapter() else { return };
    let selected = match adapter {
        Adapter::ApplicationEnv(op) if op.uses_options() => {
            // Dynamic persistence and timeout values are selected by the
            // application controller with proplists.get_value/3.
            refs.linked_modules.insert("proplists".into());
            return;
        }
        Adapter::ApplicationMetadata(_) => {
            refs.application_metadata = true;
            return;
        }
        Adapter::IoChardataToString => Chardata,
        Adapter::FileErrorFunction(_)
        | Adapter::ListDirectory { public: true, .. }
        | Adapter::ReadFile { public: true, .. } => {
            refs.helpers.insert(FileError);
            File
        }
        Adapter::WriteFile(_) => FileWrite,
        Adapter::BinaryFunction(_) => ErlangBinary,
        Adapter::StringUnicodeFunction(_) => StringUnicode,
        Adapter::SystemTime(_) => SystemTime,
        Adapter::CalendarUnixFunction(_) => Unix,
        Adapter::FileInfoFunction(_) => {
            refs.helpers.insert(FileError);
            FileInfo
        }
        Adapter::SystemFindExecutable | Adapter::SystemEnvironmentList => SystemLookup,
        Adapter::StringCase { .. } => StringCase,
        Adapter::StringReplace { .. } => StringReplace,
        Adapter::StringSplitter { .. } => StringSplitter,
        Adapter::EnumFromSource(_) | Adapter::ListSequence(ListOperation::Count) => Consumers,
        Adapter::ListSequence(ListOperation::Take) => Take,
        Adapter::ListSequence(ListOperation::Sort) => Ordering,
        Adapter::ListSequence(ListOperation::ToList) => Finite,
        Adapter::EnumFinite("Enum.random/1" | "Enum.take_random/2") => Random,
        Adapter::EnumFinite(_) => Finite,
        Adapter::EnumOrdering(_) => Ordering,
        Adapter::EnumIndexing("Enum.slide/3") => Slide,
        Adapter::EnumIndexing(_) => Indexing,
        Adapter::EnumExtrema(_) => Extrema,
        Adapter::AccessFunction(_) | Adapter::AccessGet { .. } => Access,
        Adapter::KernelPathFunction(_) => Paths,
        Adapter::MapSetFromSource(_) => MapSet,
        Adapter::CollectionInto(_) => {
            refs.helpers.insert(MapSet);
            Into
        }
        Adapter::StreamTake => StreamTake,
        Adapter::StreamComposition(_) => Transform,
        Adapter::StreamFromSource(_) => Sources,
        Adapter::StreamCycleTimers(_) => Timers,
        Adapter::CollectionChunk(_) => Chunks,
        Adapter::CollectionZip(
            "List.zip/1" | "Enum.zip/1" | "Stream.zip/1" | "Enum.zip_with/2" | "Enum.zip_reduce/3"
            | "Stream.zip_with/2",
        ) => ZipGroup,
        Adapter::CollectionZip(_) => ZipPair,
        _ => return,
    };
    refs.helpers.insert(selected);
}

impl Helper {
    pub(super) fn compile(self) -> Result<Compilation, String> {
        let (file, text) = self.source();
        let mut helper = lower(file, text, None).map_err(|failure| failure.0.message.clone())?;
        for function in &mut helper.functions {
            function.native_helper = true;
        }
        Ok(helper)
    }
}

/// Keep the runtime implementation modules and replace the names of the
/// public modules supplied by helper sources before lowering their bodies.
pub(super) fn public_name(module: &str) -> Option<&str> {
    Some(match module {
        name if name.starts_with("Elixir.ExNative.Native.") => name,
        "Elixir.ExNative.Std.Protocol.UndefinedError" => "Elixir.Protocol.UndefinedError",
        "Elixir.ExNative.Std.Calendar" => "Elixir.Calendar",
        "Elixir.ExNative.Std.Registry" => "Elixir.Registry",
        "Elixir.ExNative.Std.Task" => "Elixir.Task",
        "Elixir.ExNative.Std.GenServer" => "Elixir.GenServer",
        "Elixir.ExNative.Std.Erlang.GenServer" => "gen_server",
        "Elixir.ExNative.Std.Erlang.Global" => "global",
        "Elixir.ExNative.Std.FunctionClauseError" => "Elixir.FunctionClauseError",
        "Elixir.ExNative.Std.Erlang.Logger" => "logger",
        "Elixir.ExNative.Std.Erlang.LoggerStdH" => "logger_std_h",
        "Elixir.ExNative.Std.Erlang.LoggerFilters" => "logger_filters",
        "Elixir.ExNative.Std.Logger" => "Elixir.Logger",
        "Elixir.ExNative.Std.Logger.Utils" => "Elixir.Logger.Utils",
        "Elixir.ExNative.Std.Logger.Translator" => "Elixir.Logger.Translator",
        "Elixir.ExNative.Std.Exception" => "Elixir.Exception",
        "Elixir.ExNative.Std.IO.ANSI" => "Elixir.IO.ANSI",
        "Elixir.ExNative.Std.Logger.Formatter" => "Elixir.Logger.Formatter",
        "Elixir.ExNative.Std.Calendar.ISO" => "Elixir.Calendar.ISO",
        "Elixir.ExNative.Std.Calendar.UTCOnlyTimeZoneDatabase" => {
            "Elixir.Calendar.UTCOnlyTimeZoneDatabase"
        }
        "Elixir.ExNative.Std.Date" => "Elixir.Date",
        "Elixir.ExNative.Std.Time" => "Elixir.Time",
        "Elixir.ExNative.Std.NaiveDateTime" => "Elixir.NaiveDateTime",
        "Elixir.ExNative.Std.DateTime" => "Elixir.DateTime",
        "Elixir.ExNative.Std.Duration" => "Elixir.Duration",
        "Elixir.ExNative.Std.Enumerable.Date.Range" => "Elixir.Enumerable.Date.Range",
        "Elixir.ExNative.Std.Inspect.Date.Range" => "Elixir.Inspect.Date.Range",
        "Elixir.ExNative.Std.BadArityError" => "Elixir.BadArityError",
        "Elixir.ExNative.Std.UnicodeConversionError" => "Elixir.UnicodeConversionError",
        "Elixir.ExNative.Std.Enum.OutOfBoundsError" => "Elixir.Enum.OutOfBoundsError",
        "Elixir.ExNative.Std.File.Error" => "Elixir.File.Error",
        "Elixir.ExNative.Std.IO" => "Elixir.IO",
        "Elixir.ExNative.Std.File" => "Elixir.File",
        "Elixir.ExNative.Std.IO.StreamError" => "Elixir.IO.StreamError",
        "Elixir.ExNative.Std.Enumerable.IO.Stream" => "Elixir.Enumerable.IO.Stream",
        "Elixir.ExNative.Std.Collectable.IO.Stream" => "Elixir.Collectable.IO.Stream",
        "Elixir.ExNative.Std.Enumerable.File.Stream" => "Elixir.Enumerable.File.Stream",
        "Elixir.ExNative.Std.Collectable.File.Stream" => "Elixir.Collectable.File.Stream",
        "Elixir.ExNative.Std.Erlang.Io" => "io",
        "Elixir.ExNative.Std.Erlang.File" => "file",
        "Elixir.ExNative.Std.Regex" => "Elixir.Regex",
        "Elixir.ExNative.Std.File.CopyError" => "Elixir.File.CopyError",
        "Elixir.ExNative.Std.File.LinkError" => "Elixir.File.LinkError",
        "Elixir.ExNative.Std.File.RenameError" => "Elixir.File.RenameError",
        "Elixir.ExNative.Std.Erlang.Filelib" => "filelib",
        "Elixir.ExNative.Std.Erlang.Filename" => "filename",
        "Elixir.ExNative.Std.Path" => "Elixir.Path",
        "Elixir.ExNative.Std.String" => "Elixir.String",
        "Elixir.ExNative.Std.Kernel" => "Elixir.Kernel",
        "Elixir.ExNative.Std.Erlang.String" => "string",
        "Elixir.ExNative.Std.Erlang.IoLib" => "io_lib",
        "Elixir.ExNative.Std.Macro" => "Elixir.Macro",
        "Elixir.ExNative.Std.StringIO" => "Elixir.StringIO",
        "Elixir.ExNative.Std.Erlang.Maps" => "maps",
        "Elixir.ExNative.Std.Erlang.Calendar" => "calendar",
        "Elixir.ExNative.Std.Erlang.GbTrees" => "gb_trees",
        "Elixir.ExNative.Std.Erlang.Sets" => "sets",
        _ => return None,
    })
}

pub(super) fn provider(module: &str) -> Option<Helper> {
    use Helper::*;
    Some(match module {
        "Elixir.ExNative.Native.StructConstructor" => Struct,
        "Elixir.Task" => Task,
        "Elixir.Registry"
        | "Elixir.ExNative.Native.Registry"
        | "Elixir.ExNative.Native.RegistryOwner" => Registry,
        "Elixir.ExNative.Native.RegistryStartup" => RegistryStartup,
        "Elixir.ExNative.Native.RegistryLockServer" => RegistryLock,
        "logger"
        | "Elixir.Logger"
        | "Elixir.ExNative.Native.LoggerHandlerController"
        | "Elixir.ExNative.Native.LoggerFilters" => Logger,
        "Elixir.ExNative.Native.LoggerEvents" => LoggerEvents,
        "Elixir.ExNative.Native.LoggerReports" => LoggerReports,
        "Elixir.ExNative.Native.LoggerStandardDevice" => LoggerDevice,
        "Elixir.Logger.Utils" => LoggerUtils,
        "Elixir.Logger.Translator" => LoggerTranslator,
        "Elixir.GenServer" | "gen_server" | "global" => ServerReport,
        "logger_filters" => LoggerFilters,
        "logger_std_h" => LoggerStandard,
        "Elixir.Exception" => ExceptionText,
        "Elixir.IO.ANSI" => Ansi,
        "Elixir.Logger.Formatter" => Formatter,
        "Elixir.ExNative.Native.LoggerFormatterConfiguration" => FormatterConfig,
        "Elixir.ExNative.Native.LoggerFormatPattern" => FormatPattern,
        "Elixir.ExNative.Native.LoggerFormatterMetadata" => FormatterMetadata,
        "Elixir.FunctionClauseError" => FunctionClause,
        "Elixir.Calendar"
        | "Elixir.DateTime"
        | "Elixir.Calendar.UTCOnlyTimeZoneDatabase"
        | "Elixir.ExNative.Native.CalendarConversion" => Calendar,
        "Elixir.Date" | "Elixir.ExNative.Native.CalendarDateInspect" => Date,
        "Elixir.Time" => Time,
        "Elixir.NaiveDateTime" | "Elixir.ExNative.Native.CalendarNaiveInspect" => Naive,
        "Elixir.Calendar.ISO" | "Elixir.ExNative.Native.CalendarISOFormat" => Iso,
        "Elixir.ExNative.Native.CalendarISOText" => IsoText,
        "Elixir.ExNative.Native.CalendarISOShift" => IsoShift,
        "Elixir.ExNative.Native.CalendarISOIodata" => IsoIodata,
        "Elixir.ExNative.Native.CalendarUnix" => Unix,
        "calendar" => ErlangCalendar,
        "io_lib" => IoLib,
        "Elixir.ExNative.Native.ErlangFormatScan" => IoScan,
        "Elixir.StringIO" | "Elixir.ExNative.Native.StringDevice" => StringIo,
        "gb_trees" => ErlangTrees,
        "sets" => ErlangSets,
        "Elixir.ExNative.Native.CalendarStrftime"
        | "Elixir.ExNative.Native.CalendarStrftimeOptions" => Strftime,
        "Elixir.Duration"
        | "Elixir.ExNative.Native.CalendarDuration"
        | "Elixir.ExNative.Native.CalendarDurationInput" => Duration,
        "Elixir.ExNative.Native.CalendarDateRange"
        | "Elixir.Enumerable.Date.Range"
        | "Elixir.Inspect.Date.Range" => Range,
        "Elixir.ExNative.Native.CalendarZonedConstruction" => Zoned,
        _ => return None,
    })
}

#[test]
fn application_options_need_the_property_list_module() {
    for (owner, name, arity) in [
        ("Elixir.Application", "put_env", 4),
        ("Elixir.Application", "put_all_env", 2),
        ("Elixir.Application", "delete_env", 3),
        ("application", "set_env", 4),
        ("application", "set_env", 2),
        ("application", "unset_env", 3),
    ] {
        for (args, expected) in [(arity, true), (arity - 1, false)] {
            let mut refs = References::default();
            request(&mut refs, owner, name, args);
            assert_eq!(
                refs.linked_modules.contains("proplists"),
                expected,
                "{owner}.{name}/{args}"
            );
        }
    }
}
