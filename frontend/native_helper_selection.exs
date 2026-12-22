defmodule ExNative.Frontend.NativeHelperSelection do
  @moduledoc false

  @chunk_methods [{"chunk_while", 4}, {"chunk_by", 2}, {"chunk_every", 2}, {"chunk_every", 3}, {"chunk_every", 4}]
  @file_changes [{"mkdir", 1}, {"rmdir", 1}, {"rm", 1}]
  @file_change_bangs [{"mkdir!", 1}, {"rmdir!", 1}, {"rm!", 1}]
  @file_mutations @file_changes ++ @file_change_bangs
  @file_writes [{"write", 2}, {"write", 3}, {"write!", 2}, {"write!", 3}]
  @file_devices [{"open", 2}, {"close", 1}, {"position", 2}, {"pread", 3}, {"sync", 1}, {"datasync", 1}]
  @file_open [{"open", 1}, {"open", 2}, {"open", 3}, {"open!", 1}, {"open!", 2}, {"open!", 3}, {"close", 1}]
  @file_stream [{"stream!", 1}, {"stream!", 2}, {"stream!", 3}]
  @file_links [{"read_link", 1}, {"read_link!", 1}, {"ln", 2}, {"ln!", 2}, {"ln_s", 2}, {"ln_s!", 2}]
  @file_cd [{"cd", 1}, {"cd!", 1}, {"cd!", 2}]
  @file_type_queries [{"exists?", 1}, {"exists?", 2}, {"dir?", 1}, {"dir?", 2}, {"regular?", 1}, {"regular?", 2}]
  @file_copy [{"copy", 2}, {"copy", 3}, {"copy!", 2}, {"copy!", 3}]
  @file_rename [{"rename", 2}, {"rename!", 2}]
  @io_stream_methods [{"stream", 0}, {"stream", 1}, {"stream", 2}, {"binstream", 0}, {"binstream", 1}, {"binstream", 2}]
  @io_character_writes [{"write", 1}, {"write", 2}, {"puts", 1}, {"puts", 2}, {"inspect", 3}]
  @logger_level_calls for name <- ~w(emergency alert critical error warning notice info debug),
                         arity <- 1..3,
                         do: {name, arity}
  @logger_report_calls [{"format_report", 1}, {"format_otp_report", 1}]
  @datetime_from_unix [{"from_unix", 1}, {"from_unix", 2}, {"from_unix", 3},
                       {"from_unix!", 1}, {"from_unix!", 2}, {"from_unix!", 3}]
  @datetime_unix @datetime_from_unix ++ [{"to_unix", 1}, {"to_unix", 2}]
  @datetime_now [{"utc_now", 0}, {"utc_now", 1}, {"utc_now", 2},
                 {"now", 1}, {"now", 2}, {"now!", 1}, {"now!", 2}]
  @datetime_shift [{"shift_zone", 2}, {"shift_zone", 3}, {"shift_zone!", 2}, {"shift_zone!", 3}]
  @datetime_duration_shift [{"shift", 2}, {"shift", 3}]
  @datetime_add [{"add", 2}, {"add", 3}, {"add", 4}]
  @datetime_format [{"to_string", 1}, {"to_iso8601", 1}, {"to_iso8601", 2}, {"to_iso8601", 3}]
  @datetime_conversion [{"convert", 2}, {"convert!", 2}]
  @datetime_iso_in [{"from_iso8601", 1}, {"from_iso8601", 2}, {"from_iso8601", 3}]
  @gregorian_seconds [{"from_gregorian_seconds", 1}, {"from_gregorian_seconds", 2},
    {"from_gregorian_seconds", 3}, {"to_gregorian_seconds", 1}]
  @datetime_order [{"compare", 2}, {"before?", 2}, {"after?", 2}, {"diff", 2}, {"diff", 3}]
  @datetime_constructors [{"new", 2}, {"new", 3}, {"new", 4}, {"new!", 2}, {"new!", 3}, {"new!", 4}]
  @datetime_from_naive @datetime_constructors ++
    [{"from_naive", 2}, {"from_naive", 3}, {"from_naive!", 2}, {"from_naive!", 3}]
  @datetime_projections [{"to_naive", 1}, {"to_date", 1}, {"to_time", 1}]
  @utc_today [{"utc_today", 0}, {"utc_today", 1}]
  @utc_now [{"utc_now", 0}, {"utc_now", 1}, {"utc_now", 2}]
  @local_time_add [{"add", 2}, {"add", 3}]
  @truncate [{"truncate", 2}]
  @iso_text [{"from_iso8601", 1}, {"from_iso8601", 2}, {"from_iso8601!", 1}, {"from_iso8601!", 2},
    {"to_iso8601", 1}, {"to_iso8601", 2}]
  @iso_parsers [{"parse_date", 1}, {"parse_date", 2}, {"parse_time", 1}, {"parse_time", 2},
    {"parse_naive_datetime", 1}, {"parse_naive_datetime", 2}, {"parse_utc_datetime", 1}, {"parse_utc_datetime", 2}]
  @iso_iodata [{"date_to_iodata", 3}, {"date_to_iodata", 4}, {"time_to_iodata", 4}, {"time_to_iodata", 5},
    {"naive_datetime_to_iodata", 7}, {"naive_datetime_to_iodata", 8},
    {"datetime_to_iodata", 11}, {"datetime_to_iodata", 12}]
  @date_parts [{"day_of_week", 1}, {"day_of_week", 2}, {"day_of_year", 1}, {"quarter_of_year", 1},
    {"year_of_era", 1}, {"day_of_era", 1}, {"days_in_month", 1}, {"months_in_year", 1},
    {"leap_year?", 1}, {"beginning_of_month", 1}, {"end_of_month", 1}, {"beginning_of_week", 1},
    {"beginning_of_week", 2}, {"end_of_week", 1}, {"end_of_week", 2}]
  @iso_date_parts [{"day_of_week", 4}, {"iso_days_to_day_of_week", 2}, {"day_of_year", 3},
    {"quarter_of_year", 3}, {"year_of_era", 1}, {"year_of_era", 3}, {"day_of_era", 3},
    {"months_in_year", 1}, {"leap_year?", 1}]
  @date_ranges [{"range", 2}, {"range", 3}]
  @date_methods @utc_today ++ @date_parts ++ @date_ranges ++ [{"new", 3}, {"new", 4}, {"new!", 3}, {"new!", 4}, {"add", 2}, {"diff", 2},
    {"compare", 2}, {"before?", 2}, {"after?", 2}, {"convert", 2}, {"convert!", 2},
    {"to_iso_days", 1}, {"to_string", 1}, {"from_gregorian_days", 1},
    {"from_gregorian_days", 2}, {"to_gregorian_days", 1},
    {"from_erl", 1}, {"from_erl", 2}, {"from_erl!", 1}, {"from_erl!", 2}, {"to_erl", 1}]
  @naive_boundaries [{"beginning_of_day", 1}, {"end_of_day", 1}]
  @naive_iso_in [{"from_iso8601", 1}, {"from_iso8601", 2}, {"from_iso8601!", 1}, {"from_iso8601!", 2}]
  @naive_constructors [{"new", 2}, {"new", 6}, {"new", 7}, {"new", 8},
    {"new!", 2}, {"new!", 6}, {"new!", 7}, {"new!", 8}]
  @erl_datetime [{"from_erl", 1}, {"from_erl", 2}, {"from_erl", 3}, {"from_erl!", 1}, {"from_erl!", 2},
    {"from_erl!", 3}, {"to_erl", 1}]
  @naive_time_methods @local_time_add ++ @naive_iso_in ++ @gregorian_seconds ++ @naive_constructors ++ @erl_datetime ++ @utc_now ++
    [{"convert", 2}, {"convert!", 2}, {"to_string", 1}, {"to_date", 1}, {"to_time", 1},
    {"to_iso8601", 1}, {"to_iso8601", 2},
    {"compare", 2}, {"before?", 2}, {"after?", 2}, {"diff", 2}, {"diff", 3}]
  @time_units [{"diff", 2}, {"diff", 3}, {"to_seconds_after_midnight", 1}]
  @time_fractions @time_units ++ [{"compare", 2}, {"before?", 2}, {"after?", 2},
    {"convert", 2}, {"convert!", 2}, {"from_seconds_after_midnight", 1},
    {"from_seconds_after_midnight", 2}, {"from_seconds_after_midnight", 3}]
  @time_constructors [{"new", 3}, {"new", 4}, {"new", 5}, {"new!", 3}, {"new!", 4}, {"new!", 5}]
  @time_erl [{"from_erl", 1}, {"from_erl", 2}, {"from_erl", 3}, {"from_erl!", 1}, {"from_erl!", 2},
    {"from_erl!", 3}, {"to_erl", 1}]
  @time_methods @local_time_add ++ @time_fractions ++ @iso_text ++ @time_constructors ++ @time_erl ++ @utc_now ++
    [{"to_string", 1}]
  @iso_shifts [{"shift_date", 4}, {"shift_naive_datetime", 8}, {"shift_time", 5}]
  @strftime [{"strftime", 2}, {"strftime", 3}]
  @duration_shift_helpers for {module, methods} <- [
    {"Date", [{"shift", 2}]}, {"Time", [{"shift", 2}]},
    {"NaiveDateTime", [{"shift", 2}]}, {"DateTime", @datetime_duration_shift}
  ], file <- ["calendar_duration.ex", "kernel_struct.ex", "calendar_iso_days.ex",
              "calendar_iso_shift.ex", "system_time.ex"], do: {file, module, methods}
  @file_stat [{"stat", 1}, {"stat", 2}, {"stat!", 1}, {"stat!", 2},
              {"lstat", 1}, {"lstat", 2}, {"lstat!", 1}, {"lstat!", 2}]
  @helpers [
    {"io_lib_printable.ex", "io_lib",
      [{"printable_unicode_list", 1}, {"printable_latin1_list", 1}, {"scan_format", 2},
       {"char_list", 1}, {"latin1_char_list", 1}, {"deep_char_list", 1},
       {"deep_latin1_char_list", 1}, {"deep_unicode_char_list", 1}]},
    {"io_lib_scan.ex", "io_lib", [{"scan_format", 2}]},
    {"erlang_binary.ex", "io_lib", [{"scan_format", 2}]},
    {"io_ansi_sequences.ex", "IO.ANSI", :any},
    {"io_warning.ex", "IO", [{"warn", 2}]},
    {"binary_device.ex", "IO", [{"warn", 2}]},
    {"logger_standard_device.ex", "ExNative.Native.LoggerStandardDevice",
      [{"start", 2}, {"write", 2}, {"sync", 1}, {"stop", 1}]},
    {"logger_standard_handler.ex", "logger_std_h", :any},
    {"task.ex", "logger", [{"add_handler", 3}, {"remove_handler", 1}]},
    {"logger_metadata.ex", "logger",
      [{"get_handler_config", 0}, {"get_handler_config", 1}, {"get_handler_ids", 0},
       {"add_handler", 3}, {"remove_handler", 1},
       {"log", 2}, {"log", 3}, {"log", 4},
       {"macro_log", 3}, {"macro_log", 4}, {"macro_log", 5}] ++ @logger_level_calls},
    {"logger_metadata.ex", "logger", @logger_report_calls},
    {"logger_reports.ex", "logger", @logger_report_calls},
    {"io_lib_printable.ex", "logger", @logger_report_calls},
    {"logger_metadata.ex", "logger",
      [{"get_primary_config", 0}, {"set_primary_config", 1}, {"set_primary_config", 2},
       {"update_primary_config", 1}, {"add_primary_filter", 2}, {"remove_primary_filter", 1},
       {"compare_levels", 2}, {"allow", 2}, {"set_module_level", 2},
       {"unset_module_level", 0}, {"unset_module_level", 1},
       {"get_module_level", 0}, {"get_module_level", 1}]},
    {"logger_metadata.ex", "Logger", [{"level", 0}, {"flush", 0}]},
    {"logger_metadata.ex", "Logger",
      [{"levels", 0}, {"get_process_level", 1}, {"delete_process_level", 1},
       {"put_module_level", 2}, {"get_module_level", 1}, {"delete_module_level", 1},
       {"delete_all_module_levels", 0}]},
    {"logger_utils.ex", "Logger.Utils", [{"process_level", 2}, {"translator", 2}, {"truncate_n", 2}]},
    {"logger_translator.ex", "Logger.Translator", [{"translate", 4}]},
    {"logger_filters.ex", "logger_filters",
      [{"domain", 2}, {"level", 2}, {"progress", 2}, {"remote_gl", 2}]},
    {"macro_atom.ex", "Macro", [{"inspect_atom", 2}]},
    {"exception_text.ex", "Exception",
      [{"format_mfa", 3}, {"format_file_line", 2}, {"format_file_line", 3},
       {"format_file_line_column", 3}, {"format_file_line_column", 4}, {"format_fa", 2},
       {"format_stacktrace_entry", 1}, {"format_stacktrace", 1}]},
    {"logger_formatter.ex", "Logger.Formatter",
      [{"format_date", 1}, {"format_time", 1}, {"prune", 1}, {"truncate", 2}, {"format_event", 2}, {"new", 0}, {"new", 1}, {"format", 2}, {"format", 5},
       {"system_time_to_date_time_ms", 1}, {"system_time_to_date_time_ms", 2}]},
    {"io_ansi_sequences.ex", "Logger.Formatter", [{"format", 2}]},
    {"logger_formatter_metadata.ex", "Logger.Formatter", [{"format", 2}, {"format", 5}]},
    {"exception_text.ex", "Logger.Formatter", [{"format", 2}, {"format", 5}]},
    {"logger_metadata.ex", "Logger.Formatter", [{"format", 2}, {"format_event", 2}]},
    {"logger_reports.ex", "Logger.Formatter", [{"format", 2}, {"format_event", 2}]},
    {"io_lib_printable.ex", "Logger.Formatter", [{"format", 2}, {"format_event", 2}]},
    {"logger_format_pattern.ex", "ExNative.Native.LoggerFormatPattern", [{"parse", 1}]},
    {"logger_formatter_configuration.ex", "ExNative.Native.LoggerFormatterConfiguration", [{"build", 1}]},
    {"logger_format_pattern.ex", "ExNative.Native.LoggerFormatterConfiguration", [{"build", 1}]},
    {"logger_formatter_configuration.ex", "Logger.Formatter", [{"new", 0}, {"new", 1}]},
    {"logger_format_pattern.ex", "Logger.Formatter", [{"new", 0}, {"new", 1}]},
    {"logger_metadata.ex", "logger",
      [{"get_process_metadata", 0}, {"set_process_metadata", 1},
       {"update_process_metadata", 1}, {"unset_process_metadata", 0}]},
    {"logger_metadata.ex", "Logger", [{"metadata", 0}, {"metadata", 1},
                                        {"reset_metadata", 0}, {"reset_metadata", 1}]},
    {"datetime.ex", "Calendar",
      [{"compatible_calendars?", 2}, {"get_time_zone_database", 0}, {"put_time_zone_database", 1}] ++ @truncate},
    {"datetime.ex", "Calendar", @strftime},
    {"calendar_strftime.ex", "Calendar", @strftime},
    {"function_clause_error.ex", "Calendar", @strftime},
    {"function_clause_error.ex", "FunctionClauseError", [{"message", 1}]},
    {"date.ex", "Calendar", @strftime},
    {"naive_datetime.ex", "Calendar", @strftime},
    {"calendar_iso_days.ex", "Calendar", @strftime},
    {"system_time.ex", "Calendar", @strftime},
    {"calendar_iso_days.ex", "Calendar", [{"compatible_calendars?", 2}]},
    {"datetime.ex", "DateTime", @datetime_from_naive ++ @datetime_conversion ++ @datetime_projections},
    {"datetime.ex", "DateTime", @datetime_duration_shift},
    {"datetime.ex", "DateTime",
      @datetime_unix ++ @datetime_now ++ @datetime_shift ++ @datetime_order ++ @datetime_add ++ @datetime_format ++ @truncate ++ @datetime_iso_in ++ @gregorian_seconds},
    {"calendar_unix.ex", "DateTime", @datetime_from_unix ++ @datetime_now},
    {"calendar_iso_days.ex", "DateTime",
      @datetime_unix ++ @datetime_now ++ @datetime_shift ++ @datetime_order ++ @datetime_add ++ @datetime_format ++ @datetime_iso_in ++ @gregorian_seconds},
    {"system_time.ex", "DateTime", @datetime_unix ++ @datetime_now ++ @datetime_from_naive ++ @datetime_add ++ [{"diff", 2}, {"diff", 3}]},
    {"datetime.ex", "NaiveDateTime", @naive_time_methods ++ @naive_boundaries ++ @truncate},
    {"naive_datetime.ex", "DateTime", @datetime_from_naive},
    {"date.ex", "DateTime", @datetime_constructors},
    {"time.ex", "DateTime", @datetime_constructors},
    {"calendar_zoned_construction.ex", "DateTime", @datetime_from_naive},
    {"calendar_iso_days.ex", "DateTime", @datetime_from_naive ++ @datetime_conversion},
    {"calendar_iso_days.ex", "NaiveDateTime", @naive_time_methods ++ @naive_boundaries},
    {"system_time.ex", "NaiveDateTime", @local_time_add ++ @utc_now ++ [{"diff", 2}, {"diff", 3}]},
    {"datetime.ex", "Calendar.UTCOnlyTimeZoneDatabase",
      [{"time_zone_periods_from_wall_datetime", 2}, {"time_zone_period_from_utc_iso_days", 2}]},
    {"naive_datetime.ex", "NaiveDateTime", @naive_time_methods ++ @naive_boundaries ++ @truncate},
    {"naive_datetime.ex", "NaiveDateTime", [{"shift", 2}]},
    {"datetime.ex", "Time", @truncate},
    {"time.ex", "Time", @time_methods ++ @truncate},
    {"time.ex", "Time", [{"shift", 2}, {"__duration__!", 1}]},
    {"date.ex", "Date", @date_methods ++ @iso_text},
    {"date.ex", "Date", [{"shift", 2}, {"__duration__!", 1}]},
    {"calendar_date_range.ex", "Date", @date_ranges},
    {"enum_indexing.ex", "Date", @date_ranges},
    {"calendar_date_range.ex", "Date.Range", :any},
    {"enum_indexing.ex", "Date.Range", :any},
    {"calendar_iso_days.ex", "Date", @date_methods ++ @iso_text},
    {"datetime.ex", "Date", @date_methods ++ @iso_text},
    {"calendar_iso_days.ex", "Time", @time_methods},
    {"calendar_iso_text.ex", "Calendar.ISO", @iso_parsers ++ [{"parse_duration", 1}]},
    {"calendar_iso_text.ex", "Duration", [{"from_iso8601", 1}, {"from_iso8601!", 1}]},
    {"calendar_duration.ex", "Duration", [{"from_iso8601", 1}, {"from_iso8601!", 1}]},
    {"calendar_duration.ex", "Duration", [{"new!", 1}]},
    {"kernel_struct.ex", "Duration", [{"new!", 1}]},
    {"calendar_duration.ex", "Calendar.ISO", [{"parse_duration", 1}]},
    {"calendar_iso_days.ex", "Calendar.ISO", [{"parse_duration", 1}]},
    {"calendar_iso_days.ex", "Calendar.ISO", @iso_shifts},
    {"calendar_iso_shift.ex", "Calendar.ISO", @iso_shifts},
    {"calendar_iso_iodata.ex", "Calendar.ISO", @iso_iodata},
    {"calendar_iso_text.ex", "Date", @iso_text},
    {"calendar_iso_text.ex", "Time", @iso_text},
    {"calendar_iso_text.ex", "DateTime", @datetime_iso_in},
    {"calendar_iso_text.ex", "NaiveDateTime", @naive_iso_in},
    {"system_time.ex", "Time", @local_time_add ++ @time_units ++ @utc_now},
    {"system_time.ex", "Date", @utc_today},
    {"calendar_unix.ex", "Time", @utc_now},
    {"calendar_unix.ex", "NaiveDateTime", @utc_now},
    {"calendar_unix.ex", "Date", @utc_today},
    {"calendar_unix.ex", "erlang", [{"universaltime", 0}]},
    {"erlang_calendar.ex", "calendar",
     [{"date_to_gregorian_days", 1}, {"date_to_gregorian_days", 3},
      {"datetime_to_gregorian_seconds", 1}, {"day_of_the_week", 1}, {"day_of_the_week", 3},
      {"gregorian_days_to_date", 1}, {"gregorian_seconds_to_datetime", 1}, {"is_leap_year", 1},
      {"iso_week_number", 1}, {"last_day_of_the_month", 2}, {"rfc3339_to_system_time", 1},
      {"seconds_to_daystime", 1}, {"seconds_to_time", 1}, {"time_to_seconds", 1},
      {"valid_date", 1}, {"valid_date", 3}]},
    {"calendar_unix.ex", "calendar",
      [{"universal_time", 0}, {"system_time_to_universal_time", 2}, {"system_time_to_local_time", 2}]},
    {"calendar_unix.ex", "Calendar.ISO", [{"from_unix", 2}]},
    {"system_time.ex", "Calendar.ISO", [{"from_unix", 2}, {"iso_days_to_unit", 2}, {"shift_time_unit", 3}] ++ @iso_shifts},
    {"calendar_iso_days.ex", "Calendar.ISO", @iso_date_parts ++
      [{"naive_datetime_to_iso_days", 7}, {"naive_datetime_from_iso_days", 1},
       {"date_to_iso_days", 3}, {"date_from_iso_days", 1}, {"days_in_month", 2},
       {"time_to_day_fraction", 4}, {"time_from_day_fraction", 1},
       {"day_rollover_relative_to_midnight_utc", 0}, {"iso_days_to_unit", 2},
       {"add_day_fraction_to_iso_days", 3}, {"shift_time_unit", 3}, {"time_unit_to_precision", 1},
       {"datetime_to_string", 11}, {"datetime_to_string", 12},
       {"naive_datetime_to_string", 7}, {"naive_datetime_to_string", 8},
       {"time_to_string", 4}, {"time_to_string", 5}, {"valid_time?", 4},
       {"iso_days_to_beginning_of_day", 1}, {"iso_days_to_end_of_day", 1},
       {"shift_days", 2}, {"valid_date?", 3}, {"date_to_string", 3}, {"date_to_string", 4}] ++ @iso_parsers ++ @iso_iodata},
    {"kernel_struct.ex", "Kernel", [{"struct!", 1}, {"struct!", 2}]},
    {"kernel_struct.ex", "ExNative.Native.StructConstructor", [{"construct", 4}]},
    {"regex_import.ex", "Regex", [{"import", 1}]},
    {"erlang_map_iterator.ex", "maps", [{"iterator", 1}, {"iterator", 2}, {"next", 1},
                                       {"fold", 3}, {"foreach", 2}, {"to_list", 1}, {"get", 3},
                                       {"map", 2}, {"filter", 2}, {"filtermap", 2}]},
    {"erlang_map_iterator.ex", "Map", [{"to_list", 1}]},
    {"erlang_uri_string.ex", "uri_string", [{"compose_query", 1}, {"dissect_query", 1}, {"quote", 1}, {"unquote", 1}, {"percent_decode", 1}, {"recompose", 1}, {"parse", 1}]},
    {"erlang_uri_paths.ex", "uri_string", [{"normalize", 1}, {"resolve", 2}]},
    {"erlang_gb_trees.ex", "gb_trees", [{"from_orddict", 1}, {"lookup", 2}, {"to_list", 1}]},
    {"erlang_string_parts.ex", "string", [{"lexemes", 2}, {"split", 2}, {"split", 3}, {"replace", 4}]},
    {"erlang_string.ex", "string",
     [{"to_integer", 1}, {"find", 2}, {"find", 3}, {"prefix", 2}, {"pad", 4}, {"equal", 3}, {"uppercase", 1}, {"lowercase", 1}, {"casefold", 1},
      {"next_codepoint", 1}, {"next_grapheme", 1}, {"slice", 2}, {"slice", 3},
      {"is_empty", 1}, {"reverse", 1}, {"to_graphemes", 1},
      {"chomp", 1}, {"trim", 1}, {"trim", 2}, {"trim", 3}]},
    {"erlang_binary.ex", "binary", [
      {"at", 2}, {"bin_to_list", 1}, {"bin_to_list", 2},
      {"bin_to_list", 3}, {"decode_hex", 1}, {"decode_unsigned", 1},
      {"decode_unsigned", 2}, {"encode_hex", 1}, {"encode_hex", 2},
      {"encode_unsigned", 1}, {"encode_unsigned", 2}, {"first", 1},
      {"join", 2}, {"last", 1}, {"longest_common_prefix", 1},
      {"longest_common_suffix", 1}, {"match", 2}, {"match", 3},
      {"matches", 2}, {"matches", 3}, {"part", 2},
      {"part", 3}, {"replace", 3}, {"replace", 4}, {"split", 2}, {"split", 3}
    ]},
    {"erlang_binary.ex", "erlang", [{"binary_to_list", 1}, {"binary_to_list", 3}]},
    {"erlang_binary.ex", "String", [{"count", 2}]},
    {"string_unicode.ex", "String", [{"count", 2}, {"equivalent?", 2}, {"normalize", 2}]},
    {"erlang_binary.ex", "String", [{"replace", 3}, {"replace", 4}]},
    {"string_replace.ex", "String", [{"replace", 3}, {"replace", 4}]},
    {"string_edges.ex", "String", [{"replace_leading", 3}, {"replace_trailing", 3}, {"replace_suffix", 3}]},
    {"string_edges.ex", "String", [{"pad_leading", 2}, {"pad_leading", 3}, {"pad_trailing", 2}, {"pad_trailing", 3}]},
    {"erlang_binary.ex", "String", [{"splitter", 2}, {"splitter", 3}]},
    {"string_splitter.ex", "String", [{"splitter", 2}, {"splitter", 3}]},
    {"string_unicode.ex", "String", [{"slice", 2}]},
    {"string_unicode.ex", "String", [{"bag_distance", 2}]},
    {"string_case.ex", "String", [{"upcase", 2}, {"downcase", 2}, {"capitalize", 2}]},
    {"bad_arity_error.ex", "Exception", [{"message", 1}]},
    {"unicode_error.ex", "List", [{"to_string", 1}, {"to_charlist", 1}]},
    {"unicode_error.ex", "String", [{"to_charlist", 1}]},
    {"unicode_error.ex", "UnicodeConversionError", [{"exception", 1}]},
    {"system.ex", "System", [{"find_executable", 1}, {"get_env", 0}]},
    {"system_time.ex", "System",
      [{"convert_time_unit", 3}, {"monotonic_time", 1}, {"system_time", 1}, {"os_time", 1},
       {"time_offset", 1}]},
    {"file.ex", "File", [{"read", 1}, {"read", 2}, {"ls", 0}, {"ls", 1}]},
    {"file.ex", "File", [{"cwd!", 0}, {"read!", 1}, {"read!", 2}, {"ls!", 0}, {"ls!", 1}]},
    {"file_error.ex", "File", [{"cwd!", 0}, {"read!", 1}, {"read!", 2}, {"ls!", 0}, {"ls!", 1}]},
    {"file_error.ex", "File.Error", [{"message", 1}]},
    {"file_error.ex", "file", [{"format_error", 1}]},
    {"file.ex", "File", @file_mutations},
    {"file_error.ex", "File", @file_change_bangs},
    {"io_chardata.ex", "File", @file_mutations},
    {"file_write.ex", "file", [{"write_file", 2}, {"write_file", 3}]},
    {"file_write.ex", "File", @file_writes},
    {"file.ex", "File", @file_writes},
    {"io_chardata.ex", "File", @file_writes},
    {"file_error.ex", "File", [{"write!", 2}, {"write!", 3}]},
    {"file.ex", "File", @file_links},
    {"path.ex", "filelib", [{"wildcard", 1}, {"wildcard", 2}]},
    {"path.ex", "Path", [{"wildcard", 1}, {"wildcard", 2}]},
    {"unicode_error.ex", "Path", [{"wildcard", 1}, {"wildcard", 2}]},
    {"path.ex", "Path", [{"safe_relative", 1}, {"safe_relative", 2}, {"safe_relative_to", 2}]},
    {"file.ex", "Path", [{"safe_relative", 1}]},
    {"file_error.ex", "Path", [{"safe_relative", 1}]},
    {"io_chardata.ex", "Path", [{"safe_relative", 1}, {"safe_relative", 2}, {"safe_relative_to", 2}]},
    {"path.ex", "Path", [{"absname", 1}, {"absname", 2}]},
    {"filename_absolute.ex", "filename", [{"absname", 1}, {"absname", 2}]},
    {"file.ex", "Path", [{"absname", 1}]},
    {"file_error.ex", "Path", [{"absname", 1}]},
    {"io_chardata.ex", "Path", [{"absname", 1}, {"absname", 2}]},
    {"path.ex", "Path", [
      {"expand", 1}, {"expand", 2}, {"relative_to", 2}, {"relative_to", 3},
      {"relative_to_cwd", 1}, {"relative_to_cwd", 2}
    ]},
    {"file.ex", "Path", [{"expand", 1}, {"expand", 2}]},
    {"file_error.ex", "Path", [{"expand", 1}, {"expand", 2}]},
    {"erlang_binary.ex", "Path", [{"expand", 1}, {"expand", 2}]},
    {"io_chardata.ex", "Path", [
      {"expand", 1}, {"expand", 2}, {"relative_to", 2}, {"relative_to", 3},
      {"relative_to_cwd", 1}, {"relative_to_cwd", 2}
    ]},
    {"io_chardata.ex", "File", @file_links},
    {"file_error.ex", "File", [{"read_link!", 1}, {"ln!", 2}, {"ln_s!", 2}]},
    {"file_error.ex", "File.LinkError", [{"message", 1}]},
    {"file.ex", "File", @file_cd},
    {"io_chardata.ex", "File", @file_cd},
    {"file_error.ex", "File", [{"cd!", 1}, {"cd!", 2}]},
    {"file.ex", "File", @file_type_queries},
    {"io_chardata.ex", "File", @file_type_queries},
    {"file.ex", "File", @file_copy},
    {"io_chardata.ex", "File", @file_copy},
    {"file_error.ex", "File", [{"copy!", 2}, {"copy!", 3}]},
    {"file_error.ex", "File.CopyError", [{"message", 1}]},
    {"file.ex", "File", @file_rename},
    {"io_chardata.ex", "File", @file_rename},
    {"file_error.ex", "File", [{"rename!", 2}]},
    {"file_error.ex", "File.RenameError", [{"message", 1}]},
    {"file_info.ex", "File", @file_stat},
    {"file_info.ex", "file", [{"read_file_info", 1}, {"read_file_info", 2},
                             {"read_link_info", 1}, {"read_link_info", 2}]},
    {"file_info.ex", "File.Stat", [{"from_record", 1}, {"to_record", 1}]},
    {"io_chardata.ex", "File", @file_stat},
    {"file_error.ex", "File", [{"stat!", 1}, {"stat!", 2}, {"lstat!", 1}, {"lstat!", 2}]},
    {"io_chardata.ex", "File", [{"read", 1}, {"read", 2}, {"ls", 0}, {"ls", 1}]},
    {"io_chardata.ex", "File", [{"read!", 1}, {"read!", 2}, {"ls!", 0}, {"ls!", 1}]},
    {"io_chardata.ex", "IO", [{"chardata_to_string", 1}]},
    {"binary_device.ex", "IO", [{"binwrite", 1}, {"binwrite", 2}, {"gets", 1}, {"gets", 2}, {"getn", 1}, {"getn", 2}, {"getn", 3}]},
    {"binary_device.ex", "IO", @io_character_writes},
    {"binary_device.ex", "file", [{"write", 2}]},
    {"standard_input.ex", "file", [{"write", 2}]},
    {"standard_input.ex", "file", [{"read", 2}, {"read_line", 1}]},
    {"standard_input.ex", "IO", [{"binread", 1}, {"binread", 2}]},
    {"standard_input.ex", "IO", [{"binwrite", 1}, {"binwrite", 2}]},
    {"standard_binary_input.ex", "file", [{"read", 2}, {"read_line", 1}]},
    {"standard_input.ex", "file", @file_devices},
    {"cooked_file.ex", "file", @file_devices},
    {"binary_device.ex", "file", @file_devices},
    {"erlang_binary.ex", "file", @file_devices},
    {"io_chardata.ex", "file", @file_devices},
    {"file_open.ex", "File", @file_open},
    {"file_error.ex", "File", @file_open},
    {"standard_input.ex", "File", @file_open},
    {"cooked_file.ex", "File", @file_open},
    {"binary_device.ex", "File", @file_open},
    {"erlang_binary.ex", "File", @file_open},
    {"standard_output.ex", "File", @file_open},
    {"io_chardata.ex", "File", @file_open},
    {"file_open.ex", "File", @file_stream},
    {"file_error.ex", "File", @file_stream},
    {"file_info.ex", "File", @file_stream},
    {"file_stream.ex", "File", @file_stream},
    {"standard_input.ex", "File", @file_stream},
    {"cooked_file.ex", "File", @file_stream},
    {"binary_device.ex", "File", @file_stream},
    {"erlang_binary.ex", "File", @file_stream},
    {"standard_binary_input.ex", "File", @file_stream},
    {"standard_output.ex", "File", @file_stream},
    {"io_stream.ex", "File", @file_stream},
    {"io_chardata.ex", "File", @file_stream},
    {"standard_binary_input.ex", "IO", [{"binread", 1}, {"binread", 2}]},
    {"binary_device.ex", "IO", [{"binread", 1}, {"binread", 2}]},
    {"standard_input.ex", "io", [{"get_line", 1}, {"get_line", 2}, {"get_chars", 2}, {"get_chars", 3}]},
    {"standard_input.ex", "io", [{"getopts", 0}, {"getopts", 1}]},
    {"standard_input.ex", "io", [{"get_password", 1}]},
    {"standard_input.ex", "io", [{"setopts", 1}, {"setopts", 2}, {"request", 1}, {"request", 2}, {"requests", 1}, {"requests", 2}]},
    {"standard_input.ex", "io", [{"put_chars", 1}, {"put_chars", 2}]},
    {"standard_output.ex", "io", [{"put_chars", 1}, {"put_chars", 2}]},
    {"standard_input.ex", "IO", @io_character_writes},
    {"standard_output.ex", "IO", @io_character_writes},
    {"standard_input.ex", "IO", [{"gets", 1}, {"gets", 2}, {"getn", 1}, {"getn", 2}, {"getn", 3}]},
    {"standard_input.ex", "IO", [{"read", 1}, {"read", 2}]},
    {"binary_device.ex", "IO", [{"read", 1}, {"read", 2}, {"iodata_empty?", 1}]},
    {"binary_device.ex", "IO", @io_stream_methods},
    {"standard_input.ex", "IO", @io_stream_methods},
    {"standard_binary_input.ex", "IO", @io_stream_methods},
    {"standard_output.ex", "IO", @io_stream_methods},
    {"io_stream.ex", "IO", @io_stream_methods},
    {"io_stream.ex", "IO.StreamError", [{"message", 1}]},
    {"string_io.ex", "StringIO", :any},
    {"io_chardata.ex", "StringIO", :any},
    {"erlang_binary.ex", "StringIO", :any},
    {"registry_startup.ex", "Registry", [{"start_link", 1}, {"child_spec", 1}]},
    {"registry.ex", "Registry",
     [{"start_link", 1}, {"register", 3}, {"lookup", 2}, {"unregister", 2},
      {"keys", 2}, {"values", 3}, {"count", 1}, {"match", 3}, {"match", 4},
      {"count_match", 3}, {"count_match", 4}, {"unregister_match", 3}, {"unregister_match", 4},
      {"update_value", 3}, {"meta", 2}, {"put_meta", 3}, {"delete_meta", 2},
      {"dispatch", 3}, {"dispatch", 4}, {"count_select", 2}, {"select", 2}, {"lock", 3}]},
    {"registry_lock.ex", "Registry", [{"lock", 3}]},
    {"task.ex", "Registry", [{"dispatch", 3}, {"dispatch", 4}]},
    {"task.ex", "Task", [{"await_many", 1}, {"await_many", 2}, {"shutdown", 1}, {"shutdown", 2}]},
    {"task.ex", "Task", [{"yield_many", 1}, {"yield_many", 2}]},
    {"task.ex", "Task", [{"child_spec", 1}, {"start", 1}, {"start", 3}, {"start_link", 1}, {"start_link", 3}]},
    {"task.ex", "Task", [
      {"async", 1}, {"await", 1}, {"await", 2}, {"completed", 1}, {"ignore", 1}, {"yield", 1}, {"yield", 2}
    ]},
    {"enum_take.ex", "Enum", [{"take", 2}]},
    {"enum_consumers.ex", "Enum", :any},
    {"enum_consumers.ex", "OptionParser", [{"to_argv", 1}, {"to_argv", 2}]},
    {"option_parser_argv.ex", "OptionParser", :any},
    {"option_parser_errors.ex", "OptionParser", :any},
    {"option_parser_similarity.ex", "OptionParser", :any},
    {"option_parser_protocol_error.ex", "OptionParser", [{"to_argv", 1}, {"to_argv", 2}]},
    {"option_parser_protocol_error.ex", "String.Chars", [{"to_string", 1}]},
    {"enum_finite.ex", "Enum", [
      {"concat", 1}, {"concat", 2}, {"dedup_by", 2}, {"drop", 2}, {"flat_map_reduce", 3}, {"reduce", 2},
      {"drop_every", 2}, {"intersperse", 2}, {"map_every", 3}, {"map_intersperse", 3},
      {"map_join", 2}, {"map_reduce", 3}, {"reverse", 2}, {"scan", 2}, {"scan", 3},
      {"split_while", 2}, {"take_every", 2}, {"to_list", 1}, {"unzip", 1}, {"with_index", 1}, {"with_index", 2},
      {"slide", 3}
    ]},
    {"enum_ordering.ex", "Enum", [
      {"frequencies", 1}, {"frequencies_by", 2}, {"group_by", 2}, {"group_by", 3},
      {"sort", 1}, {"sort", 2}, {"sort_by", 2}, {"sort_by", 3}, {"uniq_by", 2}
    ]},
    {"enum_indexing.ex", "Enum", [
      {"at", 2}, {"at", 3}, {"fetch!", 2}, {"slice", 2}, {"slice", 3}, {"split", 2}, {"reverse_slice", 3},
      {"slide", 3}
    ]},
    {"enum_slide.ex", "Enum", [{"slide", 3}]},
    {"enum_random.ex", "Enum", [{"random", 1}, {"take_random", 2}]},
    {"enum_extrema.ex", "Enum", [
      {"max", 1}, {"max", 2}, {"max", 3}, {"min", 1}, {"min", 2}, {"min", 3},
      {"max_by", 2}, {"max_by", 3}, {"max_by", 4}, {"min_by", 2}, {"min_by", 3}, {"min_by", 4},
      {"min_max", 1}, {"min_max", 2}, {"min_max", 3}, {"min_max_by", 2}, {"min_max_by", 3}, {"min_max_by", 4}
    ]},
    {"access.ex", "Access", [{"get", 2}, {"get", 3}, {"get_and_update", 3}]},
    {"kernel_paths.ex", "Kernel", [{"get_in", 2}, {"put_in", 3}, {"update_in", 3}, {"get_and_update_in", 3}]},
    {"map_set.ex", "MapSet", :any},
    {"map_set.ex", "Enum", [{"into", 2}, {"into", 3}]},
    {"map_set.ex", "Stream", [{"into", 2}, {"into", 3}]},
    {"collection_into.ex", "Enum", [{"into", 2}, {"into", 3}]},
    {"collection_into.ex", "Stream", [{"into", 2}, {"into", 3}]},
    {"stream_take.ex", "Stream", [{"take", 2}]},
    {"stream_sources.ex", "Stream", [
      {"duplicate", 2}, {"from_index", 0}, {"from_index", 1}, {"repeatedly", 1}, {"run", 1}
    ]},
    {"stream_cycle_timers.ex", "Stream", [{"cycle", 1}, {"interval", 1}, {"timer", 1}]},
    {"stream_transform.ex", "Stream", [
      {"transform", 3}, {"transform", 4}, {"transform", 5}, {"flat_map", 2},
      {"concat", 1}, {"concat", 2}, {"intersperse", 2}
    ]},
    {"stream_chunks.ex", "Enum", @chunk_methods},
    {"stream_chunks.ex", "Stream", @chunk_methods},
    {"stream_zip_pair.ex", "Enum", [{"zip", 2}, {"zip_with", 3}, {"zip_reduce", 4}]},
    {"stream_zip_pair.ex", "Stream", [{"zip", 2}, {"zip_with", 3}]},
    {"stream_zip_group.ex", "List", [{"zip", 1}]},
    {"stream_zip_group.ex", "Enum", [{"zip", 1}, {"zip_with", 2}, {"zip_reduce", 3}]},
    {"stream_zip_group.ex", "Stream", [{"zip", 1}, {"zip_with", 2}]}
  ] ++ @duration_shift_helpers
  @modules @helpers |> Enum.map(&elem(&1, 1)) |> Enum.uniq()

  def select(definitions) do
    references = Enum.reduce(definitions, %{}, fn definition, references ->
      collect(definition.implementation, references)
    end)

    files =
      for {file, module, methods} <- @helpers,
          {:ok, present} <- [Map.fetch(references, module)],
          methods == :any or Enum.any?(methods, &MapSet.member?(present, &1)),
          uniq: true,
          do: file

    dependencies = [{"io_chardata.ex", "unicode_error.ex"},
                    {"erlang_calendar.ex", "calendar_iso_days.ex"},
                    {"erlang_string_parts.ex", "erlang_string.ex"},
                    {"erlang_uri_paths.ex", "erlang_uri_string.ex"},
                    {"kernel_paths.ex", "access.ex"},
                    {"io_warning.ex", "exception_text.ex"},
                    {"io_warning.ex", "io_ansi_sequences.ex"},
                    {"logger_formatter_configuration.ex", "io_ansi_sequences.ex"},
                    {"logger_formatter.ex", "logger_utils.ex"},
                    {"logger_utils.ex", "logger_metadata.ex"},
                    {"logger_utils.ex", "logger_translator.ex"},
                    {"logger_filters.ex", "logger_metadata.ex"},
                    {"logger_metadata.ex", "logger_events.ex"},
                    {"logger_metadata.ex", "logger_standard_handler.ex"},
                    {"logger_standard_handler.ex", "logger_standard_device.ex"},
                    {"logger_standard_handler.ex", "filename_absolute.ex"}]
    Enum.reduce(dependencies, files, fn {owner, helper}, selected ->
      case owner in selected and helper not in selected do
        true -> selected ++ [helper]
        false -> selected
      end
    end)
  end

  defp collect(
         %{kind: "call", module: caller, name: operation,
           args: [%{node: %{kind: "atom", value: atom}}, %{node: %{kind: "atom", value: name}},
                  %{node: %{kind: "integer", decimal: decimal}}]} = node,
         references
       ) when {caller, operation} in [{"erlang", "function_exported"}, {"Kernel", "function_exported?"}] do
    module = String.replace_prefix(atom, "Elixir.", "")

    references =
      with true <- module in @modules,
           {arity, ""} when arity in 0..255 <- Integer.parse(decimal) do
        note(references, module, name, arity)
      else
        _ -> references
      end

    collect_children(node, references)
  end

  defp collect(%{kind: "call", module: module, name: name, args: args} = node, references)
       when module in @modules do
    collect_children(node, note(references, module, name, length(args)))
  end

  defp collect(%{kind: "function_ref", module: module, name: name, arity: arity} = node, references)
       when module in @modules do
    collect_children(node, note(references, module, name, arity))
  end

  defp collect(node, references) when is_map(node), do: collect_children(node, references)
  defp collect(nodes, references) when is_list(nodes), do: Enum.reduce(nodes, references, &collect/2)
  defp collect(_leaf, references), do: references

  defp collect_children(node, references),
    do: :maps.fold(fn _key, value, references -> collect(value, references) end, references, node)

  defp note(references, module, name, arity) do
    entry = {name, arity}
    Map.update(references, module, MapSet.new([entry]), &MapSet.put(&1, entry))
  end
end
