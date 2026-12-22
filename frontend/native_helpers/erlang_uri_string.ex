defmodule ExNative.Std.Erlang.UriString do
  @moduledoc false

  def quote(data) when is_binary(data), do: encode(data)
  def quote(data) when is_list(data) do
    :binary.bin_to_list(encode(:unicode.characters_to_binary(data)))
  end

  defp encode(data) when is_binary(data) do
    case :unicode.characters_to_binary(data) do
      binary when is_binary(binary) -> binary |> escape([]) |> finish()
      {_, _, bad} -> throw({:error, :invalid_input, bad})
    end
  end

  defp escape(<<>>, acc), do: acc
  defp escape(<<byte, rest::binary>>, acc)
       when byte in ?a..?z or byte in ?A..?Z or byte in ?0..?9 or byte in [?-, ?., ?_, ?~] do
    escape(rest, [byte | acc])
  end
  defp escape(<<byte, rest::binary>>, acc) do
    escape(rest, [hex(rem(byte, 16)), hex(div(byte, 16)), ?% | acc])
  end

  defp hex(n) when n < 10, do: ?0 + n
  defp hex(n), do: ?A + n - 10

  defp finish(bytes), do: :erlang.list_to_binary(:lists.reverse(bytes))

  def unquote(:unquote)(data) when is_binary(data) or is_list(data), do: decode(data)

  def percent_decode(data) when is_binary(data) or is_list(data), do: decode(data)
  def percent_decode(data) when is_map(data) do
    :maps.map(fn key, value ->
      case key do
        component when component in [:host, :path, :userinfo, :fragment, :query] ->
          case decode(value) do
            {:error, reason, bad} -> throw({:error, {:invalid, {key, {reason, bad}}}})
            result -> result
          end
        _ -> value
      end
    end, data)
  catch
    :throw, reason -> reason
  end

  # OTP throws on bad binary input but returns the error for chardata lists.
  defp decode(data) when is_binary(data), do: raw_decode(data)
  defp decode(data) when is_list(data) do
    :unicode.characters_to_list(raw_decode(:unicode.characters_to_binary(data)))
  catch
    :throw, reason -> reason
  end

  defp raw_decode(data) when is_binary(data) do
    binary = data |> scan([]) |> finish()
    case String.valid?(binary) do
      true -> binary
      _ -> throw({:error, :invalid_utf8, binary})
    end
  end

  # A short final percent escape is literal. Check UTF-8 after processing
  # all escapes so a later invalid hex pair takes precedence.
  defp scan(<<?%, high, low, rest::binary>>, acc) do
    h = digit(high)
    l = digit(low)
    case h < 0 or l < 0 do
      true -> throw({:error, :invalid_percent_encoding, <<?%, high, low>>})
      _ -> scan(rest, [h * 16 + l | acc])
    end
  end
  defp scan(<<byte, rest::binary>>, acc), do: scan(rest, [byte | acc])
  defp scan(<<>>, acc), do: acc

  defp digit(byte) when byte in ?0..?9, do: byte - ?0
  defp digit(byte) when byte in ?a..?f, do: byte - ?a + 10
  defp digit(byte) when byte in ?A..?F, do: byte - ?A + 10
  defp digit(_), do: -1

  # Form data differs from URI components. A space becomes +, * stays
  # literal and ~ is escaped. Binary fields can contain arbitrary bytes.
  def compose_query([]), do: []
  def compose_query(pairs) when is_list(pairs) do
    compose(pairs, [], false)
  catch
    :throw, error -> error
  end

  defp compose([], bytes, lists) do
    case lists do
      true -> :lists.reverse(bytes)
      _ -> finish(bytes)
    end
  end
  defp compose([{key, value} | tail], acc, lists) do
    bytes = form_escape(query_bytes(key), acc)
    pair =
      case value do
        true -> bytes
        _ -> form_escape(query_bytes(value), [?= | bytes])
      end
    next = if tail == [], do: pair, else: [?& | pair]
    compose(tail, next, lists or is_list(key) or is_list(value))
  end

  defp query_bytes(value) when is_binary(value), do: value
  defp query_bytes(value) when is_list(value) do
    case :unicode.characters_to_binary(value) do
      data when is_binary(data) -> data
      {_, _, [bad]} when is_binary(bad) -> throw({:error, :invalid_input, bad})
      {_, _, bad} -> throw({:error, :invalid_input, bad})
    end
  end
  defp query_bytes(value), do: throw({:error, :invalid_input, value})

  defp form_escape(<<>>, acc), do: acc
  defp form_escape(<<32, rest::binary>>, acc), do: form_escape(rest, [?+ | acc])
  defp form_escape(<<byte, rest::binary>>, acc)
       when byte in ?a..?z or byte in ?A..?Z or byte in ?0..?9 or byte in [?-, ?., ?_, ?*] do
    form_escape(rest, [byte | acc])
  end
  defp form_escape(<<byte, rest::binary>>, acc) do
    form_escape(rest, [hex(rem(byte, 16)), hex(div(byte, 16)), ?% | acc])
  end

  def dissect_query(input) when is_binary(input) or is_list(input) do
    binary = query_bytes(input)
    case binary do
      "" -> []
      _ ->
        for field <- :binary.split(binary, "&", [:global]) do
          case :binary.split(field, "=") do
            [key, value] -> {form_decode(key, input), form_decode(value, input)}
            [key] -> {form_decode(key, input), true}
          end
        end
    end
  catch
    :throw, error -> error
  end

  defp form_decode(bytes, input) do
    result = bytes |> form_scan([]) |> finish() |> references([])
    if is_list(input), do: :unicode.characters_to_list(result), else: result
  end

  defp form_scan(<<?%, a, b, rest::binary>> = bytes, acc) do
    high = digit(a)
    low = digit(b)
    if high < 0 or low < 0 do
      case :unicode.characters_to_list(bytes) do
        text when is_list(text) -> throw({:error, :invalid_percent_encoding, text})
        {_, _, bad} -> throw({:error, :invalid_input, bad})
      end
    else
      form_scan(rest, [high * 16 + low | acc])
    end
  end
  defp form_scan(<<?+, rest::binary>>, acc), do: form_scan(rest, [32 | acc])
  defp form_scan(<<byte, rest::binary>>, acc) when byte < 128, do: form_scan(rest, [byte | acc])
  defp form_scan(<<point::utf8, rest::binary>>, acc) do
    form_scan(rest, :lists.reverse(:binary.bin_to_list(<<point::utf8>>), acc))
  end
  defp form_scan(<<bad, _::binary>>, _), do: throw({:error, :invalid_character, [bad]})
  defp form_scan(<<>>, acc), do: acc

  # HTML decimal character references are recognized after percent
  # decoding. Reject malformed UTF-8 at the first undecodable byte.
  defp references(<<>>, acc), do: finish(acc)
  defp references(<<"&#", rest::binary>>, acc), do: reference(rest, 0, acc)
  defp references(<<byte, rest::binary>>, acc) when byte < 128, do: references(rest, [byte | acc])
  defp references(<<point::utf8, rest::binary>>, acc) do
    references(rest, :lists.reverse(:binary.bin_to_list(<<point::utf8>>), acc))
  end
  defp references(<<bad, _::binary>>, _), do: throw({:error, :invalid_input, [bad]})

  defp reference(<<?;, rest::binary>>, point, acc) do
    references(rest, :lists.reverse(:binary.bin_to_list(<<point::utf8>>), acc))
  end
  defp reference(<<digit, rest::binary>>, value, acc) when digit in ?0..?9 do
    reference(rest, value * 10 + digit - ?0, acc)
  end
  defp reference(<<bad, _::binary>>, _, _), do: throw({:error, :invalid_input, [bad]})
end
