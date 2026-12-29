use super::Helper;
/// Keep the runtime implementation modules and replace the names of the
/// public modules supplied by helper sources before lowering their bodies.
pub(in crate::direct) fn public_name(module: &str) -> Option<&str> {
    Some(match module {
        name if name.starts_with("Elixir.ExNative.Native.") => name,
        "Elixir.ExNative.Std.Protocol.UndefinedError" => "Elixir.Protocol.UndefinedError",
        "Elixir.ExNative.Std.Calendar" => "Elixir.Calendar",
        "Elixir.ExNative.Std.Registry" => "Elixir.Registry",
        "Elixir.ExNative.Std.Task" => "Elixir.Task",
        "Elixir.ExNative.Std.Supervisor" => "Elixir.Supervisor",
        "Elixir.ExNative.Std.DynamicSupervisor" => "Elixir.DynamicSupervisor",
        "Elixir.ExNative.Std.GenServer" => "Elixir.GenServer",
        "Elixir.ExNative.Std.Erlang.GenServer" => "gen_server",
        "Elixir.ExNative.Std.Erlang.RuntimeTools" => "runtime_tools",
        "Elixir.ExNative.Std.Erlang.Ssl" => "ssl",
        "Elixir.ExNative.Std.Erlang.SslApp" => "ssl_app",
        "Elixir.ExNative.Std.Erlang.SslManager" => "ssl_manager",
        "Elixir.ExNative.Std.Erlang.TtbAutostart" => "ttb_autostart",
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
        "Elixir.ExNative.Std.String.Chars.Date" => "Elixir.String.Chars.Date",
        "Elixir.ExNative.Std.String.Chars.Time" => "Elixir.String.Chars.Time",
        "Elixir.ExNative.Std.String.Chars.NaiveDateTime" => "Elixir.String.Chars.NaiveDateTime",
        "Elixir.ExNative.Std.String.Chars.DateTime" => "Elixir.String.Chars.DateTime",
        "Elixir.ExNative.Std.Time" => "Elixir.Time",
        "Elixir.ExNative.Std.NaiveDateTime" => "Elixir.NaiveDateTime",
        "Elixir.ExNative.Std.DateTime" => "Elixir.DateTime",
        "Elixir.ExNative.Std.Duration" => "Elixir.Duration",
        "Elixir.ExNative.Std.Enumerable.Date.Range" => "Elixir.Enumerable.Date.Range",
        "Elixir.ExNative.Std.Inspect.Date.Range" => "Elixir.Inspect.Date.Range",
        "Elixir.ExNative.Std.BadArityError" => "Elixir.BadArityError",
        "Elixir.ExNative.Std.ExUnit.Assertions" => "Elixir.ExUnit.Assertions",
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
        "Elixir.ExNative.Std.Kernel.Utils" => "Elixir.Kernel.Utils",
        "Elixir.ExNative.Std.Erlang.StringParts" => "string",
        "Elixir.ExNative.Std.Erlang.String" => "string",
        "Elixir.ExNative.Std.Erlang.UriString" => "uri_string",
        "Elixir.ExNative.Std.Erlang.UriPaths" => "uri_string",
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

pub(in crate::direct) fn provider(module: &str) -> Option<Helper> {
    use Helper::*;
    Some(match module {
        "Elixir.ExNative.Native.StructConstructor" => Struct,
        "Elixir.ExUnit.Assertions" => Assertions,
        "Elixir.Task" => Task,
        "Elixir.Registry"
        | "Elixir.ExNative.Native.Registry"
        | "Elixir.ExNative.Native.RegistryOwner" => Registry,
        "Elixir.ExNative.Native.RegistryStartup" => RegistryStartup,
        "Elixir.ExNative.Native.RegistryLockServer" => RegistryLock,
        "logger" | "Elixir.ExNative.Native.LoggerHandlerController" => Logger,
        "runtime_tools" | "ttb_autostart" => RuntimeTools,
        "ssl" | "ssl_app" | "ssl_manager" | "Elixir.ExNative.Native.TlsOptions" => Ssl,
        "Elixir.Logger" => LoggerApi,
        "Elixir.ExNative.Native.LoggerFilters" | "Elixir.ExNative.Native.LoggerConfig" => {
            LoggerConfig
        }
        "Elixir.ExNative.Native.LoggerEvents" => LoggerEvents,
        "Elixir.ExNative.Native.LoggerReports" => LoggerReports,
        "Elixir.ExNative.Native.LoggerStandardDevice" => LoggerDevice,
        "Elixir.Logger.Utils" => LoggerUtils,
        "Elixir.Logger.Translator" => LoggerTranslator,
        "Elixir.Supervisor" | "Elixir.DynamicSupervisor" | "Elixir.ExNative.Native.Supervisor" => {
            Supervisor
        }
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
        | "Elixir.String.Chars.DateTime"
        | "Elixir.DateTime"
        | "Elixir.Calendar.UTCOnlyTimeZoneDatabase"
        | "Elixir.ExNative.Native.CalendarConversion" => Calendar,
        "Elixir.Date"
        | "Elixir.String.Chars.Date"
        | "Elixir.ExNative.Native.CalendarDateInspect" => Date,
        "Elixir.Time" | "Elixir.String.Chars.Time" => Time,
        "Elixir.NaiveDateTime"
        | "Elixir.String.Chars.NaiveDateTime"
        | "Elixir.ExNative.Native.CalendarNaiveInspect" => Naive,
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
