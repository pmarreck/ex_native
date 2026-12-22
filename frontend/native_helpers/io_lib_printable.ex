defmodule ExNative.Std.Erlang.IoLib do
  @moduledoc false
  @compile {:no_warn_undefined, ExNative.Native.ErlangFormatScan}

  def printable_unicode_list(value), do: printable(value, :unicode)
  def printable_latin1_list(value), do: printable(value, :latin1)
  def char_list(value), do: characters(value, :unicode, :flat)
  def latin1_char_list(value), do: characters(value, :latin1, :flat)
  def deep_char_list(value), do: characters(value, :unicode, :deep)
  def deep_latin1_char_list(value), do: characters(value, :latin1, :deep)
  def deep_unicode_char_list(value), do: deep_char_list(value)
  def scan_format(format, arguments), do: ExNative.Native.ErlangFormatScan.scan(format, arguments)
  def build_text([]), do: []
  def build_text([point | rest]) when is_integer(point), do: [point | build_text(rest)]
  def build_text([%{width: :none, precision: :none, control_char: c,
                     encoding: encoding, args: args} | rest]) do
    :erlang.++(render(c, encoding, args), build_text(rest))
  end
  def build_text(_), do: :erlang.error(:unsupported_logger_format)

  defp render(?~, _, []), do: [?~]
  defp render(?n, _, []), do: [10]
  defp render(?i, _, [_]), do: []
  defp render(?c, :unicode, [n]) when is_integer(n), do: [n]
  defp render(?c, :latin1, [n]) when is_integer(n), do: [:erlang.band(n, 255)]
  defp render(?B, _, [n]) when is_integer(n), do: Integer.to_charlist(n)
  defp render(?b, _, [n]) when is_integer(n), do: Integer.to_charlist(n)
  defp render(?s, encoding, [atom]) when is_atom(atom),
    do: string_chars(Atom.to_charlist(atom), encoding)
  defp render(?s, encoding, [data]), do: [string_chars(data, encoding)]
  defp render(_, _, _), do: :erlang.error(:unsupported_logger_format)

  defp string_chars([point | tail], :latin1) when :erlang.andalso(is_integer(point),
        :erlang.andalso(point >= 0, point <= 255)), do: [point | string_chars(tail, :latin1)]
  defp string_chars([point | tail], :unicode) when :erlang.andalso(is_integer(point), point >= 0),
    do: [point | string_chars(tail, :unicode)]
  defp string_chars([head | tail], enc), do: [string_chars(head, enc) | string_chars(tail, enc)]
  defp string_chars([], _), do: []
  defp string_chars(bytes, :latin1) when is_binary(bytes), do: :binary.bin_to_list(bytes)
  defp string_chars(bytes, :unicode) when is_binary(bytes) do
    case :unicode.characters_to_list(bytes) do
      points when is_list(points) -> points
      _ -> :binary.bin_to_list(bytes)
    end
  end
  defp string_chars(_, _), do: :erlang.error(:badarg)


  defp characters([], _encoding, _depth), do: true

  defp characters([head | rest], encoding, :deep) when is_list(head) do
    case characters(head, encoding, :deep) do
      true -> characters(rest, encoding, :deep)
      false -> false
    end
  end

  defp characters([point | rest], encoding, depth) when is_integer(point) do
    case character_code?(point, encoding) do
      true -> characters(rest, encoding, depth)
      false -> false
    end
  end

  defp characters(_term, _encoding, _depth), do: false

  defp character_code?(point, :latin1) when :erlang.andalso(point >= 0, point <= 0xFF), do: true
  defp character_code?(point, :unicode) when :erlang.andalso(point >= 0, point < 0xD800), do: true
  defp character_code?(point, :unicode) when :erlang.andalso(point > 0xDFFF, point < 0xFFFE), do: true
  defp character_code?(point, :unicode) when :erlang.andalso(point >= 0x10000, point <= 0x10FFFF), do: true
  defp character_code?(_point, _encoding), do: false

  defp printable([], _encoding), do: true

  defp printable([point | rest], encoding) when is_integer(point) do
    case accepted(point, encoding) do
      true -> printable(rest, encoding)
      false -> false
    end
  end

  defp printable(_term, _encoding), do: false

  defp accepted(point, _encoding) when :erlang.andalso(point >= 8, point <= 13), do: true
  defp accepted(27, _encoding), do: true
  defp accepted(point, _encoding) when :erlang.andalso(point >= 32, point <= 126), do: true
  defp accepted(point, :latin1) when :erlang.andalso(point >= 0xA0, point <= 0xFF), do: true
  defp accepted(point, :unicode) when :erlang.andalso(point >= 0xA0, point < 0xD800), do: true
  defp accepted(point, :unicode) when :erlang.andalso(point > 0xDFFF, point < 0xFFFE), do: true
  defp accepted(point, :unicode) when :erlang.andalso(point >= 0x10000, point <= 0x10FFFF), do: true
  defp accepted(_point, _encoding), do: false
end
