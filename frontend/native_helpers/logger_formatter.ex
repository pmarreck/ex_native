defmodule ExNative.Std.Logger.Formatter do
  @moduledoc false
  @compile {:no_warn_undefined, ExNative.Native.LoggerFormatterConfiguration}
  @compile {:no_warn_undefined, ExNative.Native.LoggerFormatterMetadata}

  def new, do: ExNative.Native.LoggerFormatterConfiguration.build([])

  def format({module, function}, level, message, timestamp, metadata),
    do: :erlang.apply(module, function, [level, message, timestamp, metadata])

  def format(template, level, message, timestamp, metadata) do
    Enum.map(template, fn item -> substitute(item, level, message, timestamp, metadata) end)
  end

  defp substitute(:message, _level, message, _timestamp, _metadata), do: message
  defp substitute(:date, _level, _message, {date, _}, _metadata), do: format_date(date)
  defp substitute(:time, _level, _message, {_, time}, _metadata), do: format_time(time)
  defp substitute(:node, _level, _message, _timestamp, _metadata), do: Atom.to_string(node())
  defp substitute(:level, level, _message, _timestamp, _metadata), do: Atom.to_string(level)
  defp substitute(:levelpad, :info, _message, _timestamp, _metadata), do: " "
  defp substitute(:levelpad, :warn, _message, _timestamp, _metadata), do: " "
  defp substitute(:levelpad, _level, _message, _timestamp, _metadata), do: ""
  defp substitute(:metadata, _level, _message, _timestamp, []), do: ""

  defp substitute(:metadata, _level, _message, _timestamp, metadata),
    do: ExNative.Native.LoggerFormatterMetadata.entries(metadata)

  defp substitute(literal, _level, _message, _timestamp, _metadata), do: literal

  def format_date({year, month, day}) do
    [Integer.to_string(year), ?-, decimal(month, 2), ?-, decimal(day, 2)]
  end

  def format_time({hour, minute, second, millisecond}) do
    [decimal(hour, 2), ?:, decimal(minute, 2), ?:, decimal(second, 2),
     ?., decimal(millisecond, 3)]
  end

  def system_time_to_date_time_ms(timestamp), do: system_time_to_date_time_ms(timestamp, false)

  def system_time_to_date_time_ms(timestamp, utc?) do
    milliseconds = div(rem(timestamp, 1_000_000), 1000)
    calendar_time =
      case utc? do
        true -> :calendar.system_time_to_universal_time(timestamp, :microsecond)
        false -> :calendar.system_time_to_local_time(timestamp, :microsecond)
      end

    attach_milliseconds(calendar_time, milliseconds)
  end

  defp attach_milliseconds({date, {hour, minute, second}}, fraction) do
    {date, {hour, minute, second, fraction}}
  end

  def format_event(%{msg: message, meta: metadata}, limit),
    do: event_text(message, metadata, limit)

  defp event_text({:string, message}, _metadata, limit), do: truncate_event_text(message, limit)

  defp event_text({:report, report}, %{report_cb: callback} = metadata, limit)
       when is_function(callback, 1) do
    case callback === (&:logger.format_otp_report/1) do
      true -> report_text(report, limit)
      false -> event_text(callback.(report), metadata, limit)
    end
  end

  defp event_text({:report, report}, %{report_cb: callback}, limit)
       when is_function(callback, 2),
       do: callback.(report, %{depth: :unlimited, chars_limit: limit, single_line: false})

  defp event_text({:report, report}, _metadata, limit), do: report_text(report, limit)

  defp event_text({format, arguments}, _metadata, limit)
       when :erlang.andalso(format !== :string, format !== :report) do
    scanned = Logger.Utils.scan_inspect(format, arguments, limit)
    truncate_event_text(:io_lib.build_text(scanned), limit)
  end

  defp report_text(data, limit) when is_map(data), do: report_text(Map.to_list(data), limit)

  defp report_text(data, limit) do
    options = Application.fetch_env!(:logger, :translator_inspect_opts)
    truncate_event_text(inspect_report(data, options), limit)
  end

  defp inspect_report(data, []), do: Kernel.inspect(data)
  defp inspect_report(data, [_ | _] = options), do: Kernel.inspect(data, options)

  defp truncate_event_text(data, limit) when is_binary(data), do: truncate(data, limit)

  defp truncate_event_text(data, limit) when is_list(data) do
    truncate(data, limit)
  rescue
    error in ArgumentError -> Exception.message(error)
  end

  def truncate(data, :infinity) when is_binary(data), do: data
  def truncate(data, :infinity) when is_list(data), do: data

  def truncate(data, limit) when :erlang.andalso(is_integer(limit), limit >= 0) do
    case Logger.Utils.truncate_n(data, limit) do
      {shortened, remaining} when remaining < 0 -> [shortened, " (truncated)"]
      {shortened, _remaining} -> shortened
    end
  end

  def prune(data) when is_binary(data), do: repair_binary(data, [])
  def prune([]), do: []
  def prune([_ | _] = data), do: repair_list(data, [])
  def prune(_), do: replacement()

  defp repair_list([head | rest], reversed), do: repair_list(rest, [repair_element(head) | reversed])
  defp repair_list([], reversed), do: :lists.reverse(reversed)
  defp repair_list(tail, reversed), do: :erlang.++(:lists.reverse(reversed), prune(tail))

  defp repair_element(codepoint)
       when :erlang.andalso(is_integer(codepoint), :erlang.andalso(codepoint >= 0, codepoint <= 0x10FFFF)),
       do: codepoint

  defp repair_element(other), do: prune(other)

  @spec repair_binary(binary(), [binary()]) :: binary()
  defp repair_binary(data, reversed) do
    case :unicode.characters_to_binary(data) do
      text when is_binary(text) -> finish_binary(text, reversed)
      {_reason, prefix, <<_byte, rest::binary>>} ->
        repair_binary(rest, [replacement(), prefix | reversed])
    end
  end

  defp replacement, do: <<0xFFFD::utf8>>

  defp finish_binary(text, []), do: text
  defp finish_binary(text, reversed),
    do: :erlang.iolist_to_binary(:lists.reverse([text | reversed]))

  defp decimal(value, width) do
    digits = Integer.to_string(value)
    case {width, value < 10, value < 100} do
      {3, true, _} -> [?0, ?0, digits]
      {3, false, true} -> [?0, digits]
      {2, true, _} -> [?0, digits]
      _ -> digits
    end
  end
end
