defmodule ExNative.Std.Logger.Utils do
  @moduledoc false

  def translator(%{meta: %{domain: [:otp | _]}}, %{otp: false}), do: :stop
  def translator(%{meta: %{domain: [:otp, :sasl | _]}}, %{sasl: false}), do: :stop
  def translator(%{meta: %{domain: [:supervisor_report | _]}}, %{sasl: false}), do: :stop
  def translator(_, %{translators: []}), do: :ignore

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

  def truncate_n(data, remaining) when is_binary(data) do
    next = remaining - byte_size(data)
    case next < 0 do
      true -> {cut_binary(data, remaining), next}
      false -> {data, next}
    end
  end

  def truncate_n(point, remaining) when :erlang.andalso(is_integer(point), point >= 0) do
    width =
      cond do
        point < 0x80 -> 1
        point < 0x800 -> 2
        point < 0x10000 -> 3
        true -> 4
      end

    {point, remaining - width}
  end

  def truncate_n(data, remaining) when is_list(data), do: cut_list(data, remaining, [])

  def truncate_n(other, _remaining) do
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
    {last, next} = truncate_n(tail, remaining)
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
