defmodule ExNative.Frontend.NativeHelperSelection do
  @moduledoc false

  @chunk_methods [{"chunk_while", 4}, {"chunk_by", 2}, {"chunk_every", 2}, {"chunk_every", 3}, {"chunk_every", 4}]
  @file_changes [{"mkdir", 1}, {"rmdir", 1}, {"rm", 1}]
  @file_change_bangs [{"mkdir!", 1}, {"rmdir!", 1}, {"rm!", 1}]
  @file_mutations @file_changes ++ @file_change_bangs
  @file_writes [{"write", 2}, {"write", 3}, {"write!", 2}, {"write!", 3}]
  @file_links [{"read_link", 1}, {"read_link!", 1}, {"ln", 2}, {"ln!", 2}, {"ln_s", 2}, {"ln_s!", 2}]
  @file_cd [{"cd", 1}, {"cd!", 1}, {"cd!", 2}]
  @file_type_queries [{"exists?", 1}, {"exists?", 2}, {"dir?", 1}, {"dir?", 2}, {"regular?", 1}, {"regular?", 2}]
  @file_copy [{"copy", 2}, {"copy", 3}, {"copy!", 2}, {"copy!", 3}]
  @file_rename [{"rename", 2}, {"rename!", 2}]
  @io_stream_methods [{"stream", 0}, {"stream", 1}, {"stream", 2}, {"binstream", 0}, {"binstream", 1}, {"binstream", 2}]
  @io_character_writes [{"write", 1}, {"write", 2}, {"puts", 1}, {"puts", 2}]
  @datetime_from_unix [{"from_unix", 1}, {"from_unix", 2}, {"from_unix", 3},
                       {"from_unix!", 1}, {"from_unix!", 2}, {"from_unix!", 3}]
  @datetime_unix @datetime_from_unix ++ [{"to_unix", 1}, {"to_unix", 2}]
  @datetime_now [{"utc_now", 0}, {"utc_now", 1}, {"utc_now", 2},
                 {"now", 1}, {"now", 2}, {"now!", 1}, {"now!", 2}]
  @datetime_shift [{"shift_zone", 2}, {"shift_zone", 3}, {"shift_zone!", 2}, {"shift_zone!", 3}]
  @datetime_add [{"add", 2}, {"add", 3}, {"add", 4}]
  @datetime_format [{"to_string", 1}]
  @datetime_order [{"compare", 2}, {"before?", 2}, {"after?", 2}, {"diff", 2}, {"diff", 3}]
  @datetime_from_naive [{"from_naive", 2}, {"from_naive", 3}]
  @local_time_add [{"add", 2}, {"add", 3}]
  @truncate [{"truncate", 2}]
  @date_methods [{"new", 3}, {"new", 4}, {"new!", 3}, {"new!", 4}, {"add", 2}, {"diff", 2},
    {"compare", 2}, {"before?", 2}, {"after?", 2}, {"convert", 2}, {"convert!", 2},
    {"to_iso_days", 1}, {"to_string", 1}]
  @naive_boundaries [{"beginning_of_day", 1}, {"end_of_day", 1}]
  @naive_time_methods @local_time_add ++ [{"convert", 2}, {"convert!", 2}, {"to_string", 1},
    {"compare", 2}, {"before?", 2}, {"after?", 2}, {"diff", 2}, {"diff", 3}]
  @time_units [{"diff", 2}, {"diff", 3}, {"to_seconds_after_midnight", 1}]
  @time_fractions @time_units ++ [{"compare", 2}, {"before?", 2}, {"after?", 2},
    {"convert", 2}, {"convert!", 2}, {"from_seconds_after_midnight", 1},
    {"from_seconds_after_midnight", 2}, {"from_seconds_after_midnight", 3}]
  @helpers [
    {"datetime.ex", "Calendar",
      [{"compatible_calendars?", 2}, {"get_time_zone_database", 0}, {"put_time_zone_database", 1}] ++ @truncate},
    {"calendar_iso_days.ex", "Calendar", [{"compatible_calendars?", 2}]},
    {"datetime.ex", "DateTime", @datetime_from_naive ++ [{"convert", 2}]},
    {"datetime.ex", "DateTime",
      @datetime_unix ++ @datetime_now ++ @datetime_shift ++ @datetime_order ++ @datetime_add ++ @datetime_format ++ @truncate},
    {"calendar_unix.ex", "DateTime", @datetime_from_unix ++ @datetime_now},
    {"calendar_iso_days.ex", "DateTime",
      @datetime_unix ++ @datetime_now ++ @datetime_shift ++ @datetime_order ++ @datetime_add ++ @datetime_format},
    {"system_time.ex", "DateTime", @datetime_unix ++ @datetime_now ++ @datetime_from_naive ++ @datetime_add ++ [{"diff", 2}, {"diff", 3}]},
    {"datetime.ex", "NaiveDateTime", @naive_time_methods ++ @naive_boundaries ++ @truncate},
    {"naive_datetime.ex", "DateTime", @datetime_from_naive},
    {"calendar_iso_days.ex", "DateTime", @datetime_from_naive ++ [{"convert", 2}]},
    {"calendar_iso_days.ex", "NaiveDateTime", @naive_time_methods ++ @naive_boundaries},
    {"system_time.ex", "NaiveDateTime", @local_time_add ++ [{"diff", 2}, {"diff", 3}]},
    {"datetime.ex", "Calendar.UTCOnlyTimeZoneDatabase",
      [{"time_zone_periods_from_wall_datetime", 2}, {"time_zone_period_from_utc_iso_days", 2}]},
    {"naive_datetime.ex", "NaiveDateTime", @naive_time_methods ++ @naive_boundaries ++ @truncate},
    {"datetime.ex", "Time", @truncate},
    {"time.ex", "Time", @local_time_add ++ @time_fractions ++ @truncate},
    {"date.ex", "Date", @date_methods},
    {"calendar_iso_days.ex", "Date", @date_methods},
    {"datetime.ex", "Date", @date_methods},
    {"calendar_iso_days.ex", "Time", @local_time_add ++ @time_fractions},
    {"system_time.ex", "Time", @local_time_add ++ @time_units},
    {"calendar_unix.ex", "erlang", [{"universaltime", 0}]},
    {"calendar_unix.ex", "calendar", [{"universal_time", 0}]},
    {"calendar_unix.ex", "Calendar.ISO", [{"from_unix", 2}]},
    {"system_time.ex", "Calendar.ISO", [{"from_unix", 2}, {"iso_days_to_unit", 2}, {"shift_time_unit", 3}]},
    {"calendar_iso_days.ex", "Calendar.ISO",
      [{"naive_datetime_to_iso_days", 7}, {"naive_datetime_from_iso_days", 1},
       {"date_to_iso_days", 3}, {"date_from_iso_days", 1}, {"days_in_month", 2},
       {"time_to_day_fraction", 4}, {"time_from_day_fraction", 1},
       {"day_rollover_relative_to_midnight_utc", 0}, {"iso_days_to_unit", 2},
       {"add_day_fraction_to_iso_days", 3}, {"shift_time_unit", 3}, {"time_unit_to_precision", 1},
       {"datetime_to_string", 11}, {"datetime_to_string", 12},
       {"naive_datetime_to_string", 7}, {"naive_datetime_to_string", 8},
       {"iso_days_to_beginning_of_day", 1}, {"iso_days_to_end_of_day", 1},
       {"shift_days", 2}, {"valid_date?", 3}, {"date_to_string", 3}, {"date_to_string", 4}]},
    {"kernel_struct.ex", "Kernel", [{"struct!", 1}, {"struct!", 2}]},
    {"kernel_struct.ex", "ExNative.Native.StructConstructor", [{"construct", 4}]},
    {"regex_import.ex", "Regex", [{"import", 1}]},
    {"erlang_map_iterator.ex", "maps", [{"iterator", 1}, {"iterator", 2}, {"next", 1},
                                       {"fold", 3}, {"foreach", 2}, {"to_list", 1}, {"get", 3},
                                       {"map", 2}, {"filter", 2}, {"filtermap", 2}]},
    {"erlang_map_iterator.ex", "Map", [{"to_list", 1}]},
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
    {"io_chardata.ex", "File", [{"read", 1}, {"read", 2}, {"ls", 0}, {"ls", 1}]},
    {"io_chardata.ex", "File", [{"read!", 1}, {"read!", 2}, {"ls!", 0}, {"ls!", 1}]},
    {"io_chardata.ex", "IO", [{"chardata_to_string", 1}]},
    {"binary_device.ex", "IO", [{"binwrite", 1}, {"binwrite", 2}, {"gets", 1}, {"gets", 2}, {"getn", 1}, {"getn", 2}, {"getn", 3}]},
    {"binary_device.ex", "IO", @io_character_writes},
    {"binary_device.ex", "file", [{"write", 2}]},
    {"standard_input.ex", "file", [{"write", 2}]},
    {"standard_input.ex", "file", [{"read", 2}, {"read_line", 1}]},
    {"standard_input.ex", "IO", [{"binread", 1}, {"binread", 2}]},
    {"standard_binary_input.ex", "file", [{"read", 2}, {"read_line", 1}]},
    {"standard_binary_input.ex", "IO", [{"binread", 1}, {"binread", 2}]},
    {"binary_device.ex", "IO", [{"binread", 1}, {"binread", 2}]},
    {"standard_input.ex", "io", [{"get_line", 1}, {"get_line", 2}, {"get_chars", 2}, {"get_chars", 3}]},
    {"standard_input.ex", "io", [{"getopts", 0}, {"getopts", 1}]},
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
    {"registry_startup.ex", "Registry", [{"start_link", 1}, {"child_spec", 1}]},
    {"registry.ex", "Registry",
     [{"start_link", 1}, {"register", 3}, {"lookup", 2}, {"unregister", 2},
      {"keys", 2}, {"values", 3}, {"count", 1}, {"match", 3}, {"match", 4},
      {"count_match", 3}, {"count_match", 4}, {"unregister_match", 3}, {"unregister_match", 4},
      {"update_value", 3}, {"meta", 2}, {"put_meta", 3}, {"delete_meta", 2},
      {"dispatch", 3}, {"dispatch", 4}, {"count_select", 2}, {"select", 2}, {"lock", 3}]},
    {"registry_lock.ex", "Registry", [{"lock", 3}]},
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
    {"stream_zip_group.ex", "Enum", [{"zip", 1}, {"zip_with", 2}, {"zip_reduce", 3}]},
    {"stream_zip_group.ex", "Stream", [{"zip", 1}, {"zip_with", 2}]}
  ]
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

    # The IO helper delegates list input to List.to_string/1.
    if "io_chardata.ex" in files and "unicode_error.ex" not in files do
      files ++ ["unicode_error.ex"]
    else
      files
    end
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
