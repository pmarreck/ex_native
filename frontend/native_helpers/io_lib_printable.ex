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
