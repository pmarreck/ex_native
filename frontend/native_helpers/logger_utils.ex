defmodule ExNative.Std.Logger.Utils do
  @moduledoc false
  def scan_inspect(format, args, limit) do
    specs = :io_lib.scan_format(format, cut_args(args, limit))
    for spec <- specs, do: inspect_spec(spec)
  end

  defp cut_args(args, :infinity), do: args
  defp cut_args([], _), do: []
  defp cut_args([bytes | tail], left) when is_binary(bytes) do
    {prefix, next} = truncate_n(bytes, left)
    [prefix | cut_args(tail, next)]
  end
  defp cut_args([head | tail], left), do: [head | cut_args(tail, left)]

  defp inspect_spec(%{control_char: c, args: [value], width: :none, strings: true})
       when :erlang.orelse(c == ?w, c == ?p) do
    %{width: :none, adjust: :right, encoding: :unicode, strings: true, pad_char: 32,
      precision: :none, maps_order: :undefined, control_char: ?s, args: [Kernel.inspect(value)]}
  end
  defp inspect_spec(other), do: other


  def translator(%{meta: %{domain: [:otp | _]}}, %{otp: false}), do: :stop
  def translator(%{meta: %{domain: [:otp, :sasl | _]}}, %{sasl: false}), do: :stop
  def translator(%{meta: %{domain: [:supervisor_report | _]}}, %{sasl: false}), do: :stop
  def translator(_, %{translators: []}), do: :ignore
  def translator(%{msg: {:string, _}}, _), do: :ignore

  def translator(%{msg: message, meta: metadata, level: level} = event,
                 %{translators: translators}) do
    # Primary configuration validates levels before storing them.
    # The same map also contains the metadata and filter list.
    minimum = case :logger.get_primary_config() do
      %{level: configured} when is_atom(configured) -> configured
      _ -> :erlang.error(:badarg)
    end
    {kind, data} = translation_input(message)

    try do
      dispatch(translators, minimum, level, kind, data)
    rescue
      error in RuntimeError ->
        failed(event, RuntimeError, Exception.message(error), __STACKTRACE__)
      error in ArgumentError ->
        failed(event, ArgumentError, Exception.message(error), __STACKTRACE__)
      error in ArithmeticError ->
        failed(event, ArithmeticError, Exception.message(error), __STACKTRACE__)
    else
      :none -> :ignore
      :skip -> :stop
      {:ok, text} -> translated(event, metadata, text)
      {:ok, text, extra} -> translated(event, Enum.into(extra, metadata), text)
      result -> :erlang.error({:try_clause, result})
    end
  end

  defp failed(event, class, message, frames) do
    banner = <<"** (", inspect(class)::binary, ") ", message::binary>>
    detail = case frames do
      [] -> banner
      _ -> <<banner::binary, ?\n, Exception.format_stacktrace(frames)::binary>>
    end
    %{event | msg: {:string, ["Failure while translating Erlang's logger event\n", detail]}}
  end

  defp dispatch([], _minimum, _level, _kind, _data), do: :none

  defp dispatch([{module, function} | rest], minimum, level, kind, data) do
    result = apply(module, function, [minimum, level, kind, data])
    case result do
      :none -> dispatch(rest, minimum, level, kind, data)
      _ -> result
    end
  end

  defp translation_input({:report, %{label: label, report: value} = report})
       when map_size(report) == 2, do: {:report, {label, value}}

  defp translation_input({:report, %{label: {:error_logger, _}, format: fmt, args: args}}),
    do: {:format, {fmt, args}}

  defp translation_input({:report, report}), do: {:report, {:logger, report}}
  defp translation_input({fmt, args}), do: {:format, {fmt, args}}

  defp translated(%{msg: {:report, report}} = event, metadata, text) do
    message = translated_report(report, text)
    callback = &Logger.Utils.translated_cb/1
    %{event | msg: {:report, message}, meta: Map.put(metadata, :report_cb, callback)}
  end

  defp translated(event, metadata, text), do: %{event | msg: {:string, text}, meta: metadata}

  defp translated_report(report, text) when is_list(report), do: [{:elixir_translation, text} | report]
  defp translated_report(report, text) when is_map(report), do: Map.put(report, :elixir_translation, text)
  defp translated_report(report, _text), do: :erlang.error({:badmap, report})

  def translated_cb(%{elixir_translation: text}), do: {[?~, ?t, ?s], [text]}
  def translated_cb(report) when is_list(report), do: {[?~, ?t, ?s], [Keyword.get(report, :elixir_translation)]}

  def process_level(%{level: level}, _argument) do
    case Logger.get_process_level(self()) do
      nil ->
        :ignore

      threshold ->
        case :logger.compare_levels(level, threshold) do
          :lt -> :stop
          _ -> :ignore
        end
    end
  end

  def truncate_n(_data, remaining) when remaining < 0, do: {"", remaining}

  def truncate_n(data, remaining) when is_list(data), do: cut_list(data, remaining, [])
  def truncate_n(data, remaining), do: truncate_scalar(data, remaining)

  defp truncate_scalar(data, remaining) when is_binary(data) do
    next = remaining - byte_size(data)
    case next < 0 do
      true -> {cut_binary(data, remaining), next}
      false -> {data, next}
    end
  end

  defp truncate_scalar(point, remaining) when :erlang.andalso(is_integer(point), point >= 0) do
    width =
      cond do
        point < 0x80 -> 1
        point < 0x800 -> 2
        point < 0x10000 -> 3
        true -> 4
      end

    {point, remaining - width}
  end

  defp truncate_scalar(other, _remaining) do
    term = Kernel.inspect(other)
    message = <<"cannot truncate chardata because it contains something that is not valid chardata: ", term::binary>>
    :erlang.error(%ArgumentError{message: message})
  end

  defp cut_list(_data, remaining, reversed) when remaining < 0,
    do: {:lists.reverse(reversed), remaining}

  defp cut_list([], remaining, reversed), do: {:lists.reverse(reversed), remaining}

  defp cut_list([head | tail], remaining, reversed) do
    {element, next} = truncate_n(head, remaining)
    cut_list(tail, next, [element | reversed])
  end

  defp cut_list(tail, remaining, reversed) do
    # Both list forms matched above. This improper tail cannot recurse
    # into the list walker, even when the head contains nested chardata.
    {last, next} = truncate_scalar(tail, remaining)
    {:erlang.++(:lists.reverse(reversed), last), next}
  end

  defp cut_binary(data, length) do
    # Logger only repairs the end of the cut, so malformed bytes farther back are retained.
    offset = :erlang.max(0, length - 13)
    suffix = :erlang.binary_part(data, offset, length - offset)
    boundary = last_codepoint_end(suffix, length, offset)
    :erlang.binary_part(data, 0, boundary)
  end

  defp last_codepoint_end(<<_point::utf8, rest::binary>>, length, _end),
    do: last_codepoint_end(rest, length, length - byte_size(rest))

  defp last_codepoint_end(<<_invalid, rest::binary>>, length, boundary),
    do: last_codepoint_end(rest, length, boundary)

  defp last_codepoint_end(<<>>, _length, boundary), do: boundary
end
