//! Native adapters can call helper functions written in Elixir. Compile
//! the selected sources and their dependencies once per program.
use super::{Compilation, References, lower, module_name};
use crate::analysis::{Adapter, FunctionId, ListOperation};
mod names;
pub(super) use names::{provider, public_name};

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
    Supervisor => "supervisor",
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
    ErlangStringParts => "erlang_string_parts",
    ErlangUriString => "erlang_uri_string",
    MapIterator => "erlang_map_iterator",
    Struct => "kernel_struct",
    KernelUtils => "kernel_utils",
    OptionArgv => "option_parser_argv",
    OptionErrors => "option_parser_errors",
    OptionSimilarity => "option_parser_similarity",
    ProtocolError => "option_parser_protocol_error",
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
        ("Elixir.DynamicSupervisor", "init") if arity == 1 => {
            refs.helpers.insert(Supervisor);
            return;
        }
        ("Elixir.Supervisor", "stop") if (1..=3).contains(&arity) => {
            refs.helpers.insert(Supervisor);
            return;
        }
        ("Elixir.Supervisor", "child_spec" | "init") if arity == 2 => {
            refs.helpers.insert(Supervisor);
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
        | ("io", "get_chars" | "get_line" | "getopts" | "setopts" | "requests" | "get_password")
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
        (
            "uri_string",
            "quote" | "unquote" | "percent_decode" | "compose_query" | "dissect_query",
        ) if arity == 1 => {
            refs.helpers.insert(ErlangUriString);
            return;
        }
        ("string", "split") if matches!(arity, 2 | 3) => {
            refs.helpers.insert(ErlangStringParts);
            return;
        }
        ("string", "lexemes") if arity == 2 => {
            refs.helpers.insert(ErlangStringParts);
            return;
        }
        ("string", "replace") if arity == 4 => {
            refs.helpers.insert(ErlangStringParts);
            return;
        }
        ("string", name)
            if matches!(
                (name, arity),
                (
                    "next_codepoint" | "next_grapheme" | "is_empty" | "reverse" | "to_graphemes",
                    1
                ) | ("slice" | "find", 2 | 3)
                    | ("equal", 3)
                    | ("prefix", 2)
                    | ("pad", 4)
                    | ("trim", 1..=3)
                    | (
                        "chomp" | "to_integer" | "uppercase" | "lowercase" | "casefold",
                        1
                    )
            ) =>
        {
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
        ("Elixir.Kernel.Utils", "destructure") if arity == 2 => {
            refs.helpers.insert(KernelUtils);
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
            refs.helpers.insert(ProtocolError);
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
    let id = FunctionId::new(module_name(module), name, arity);
    let Some(adapter) = id.adapter() else { return };
    let selected = match adapter {
        Adapter::GenServer(op) if op.callback_index(arity).is_some() => ServerReport,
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

#[test]
fn every_public_erlang_string_function_selects_its_own_helper() {
    let helper = Helper::ErlangString.compile().unwrap();
    let mut tested = 0;
    for function in helper.functions.iter().filter(|f| f.public) {
        let mut refs = References::default();
        request(&mut refs, &function.module, &function.name, function.arity);
        assert!(
            refs.helpers.contains(&Helper::ErlangString),
            "{}.{}/{}",
            function.module,
            function.name,
            function.arity
        );
        tested += 1;
    }
    assert!(tested >= 19);
}

#[test]
fn uri_string_exports_select_their_source() {
    let helper = Helper::ErlangUriString.compile().unwrap();
    let mut names = Vec::new();
    for f in helper.functions.iter().filter(|f| f.public) {
        assert_eq!(f.module, "uri_string");
        assert_eq!(f.arity, 1);
        let mut refs = References::default();
        request(&mut refs, &f.module, &f.name, f.arity);
        assert!(refs.helpers.contains(&Helper::ErlangUriString));
        names.push(f.name.as_str());
    }
    names.sort();
    assert_eq!(
        names,
        [
            "compose_query",
            "dissect_query",
            "percent_decode",
            "quote",
            "unquote"
        ]
    );
}

#[test]
fn string_parts_select_their_own_helper() {
    let helper = Helper::ErlangStringParts.compile().unwrap();
    let mut count = 0;
    for function in helper.functions.iter().filter(|f| f.public) {
        assert_eq!(function.module, "string");
        let mut refs = References::default();
        request(&mut refs, &function.module, &function.name, function.arity);
        assert!(refs.helpers.contains(&Helper::ErlangStringParts));
        count += 1;
    }
    assert!(count >= 4);
}
