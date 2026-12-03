defmodule NativeUnicodeConversionContract do
  def main do
    pair([])
    pair(<<>>)
    pair("µ🦀")
    pair([65, 233, 129408])
    pair([65, -1, 66])
    pair([65, 0xD800, 66])
    pair([65, 0x10FFFF])
    pair([65, 0x110000, 66])
    pair([65, 1208925819614629174706176, 66])
    pair(<<65, 0xC0>>)
    pair(<<65, 0xC0, 0x80>>)
    pair(<<65, 0xE0, 0x80>>)
    pair(<<65, 0xE0, 0xFF>>)
    pair(<<65, 0xF4, 0x90, 0x80>>)
    pair(<<65, 0xF4, 0x90, 0x80, 0x80>>)
    pair(<<65, 0xF7, 0x80, 0x80>>)
    pair(<<65, 0xF8>>)
    pair(<<65, 0xFF, 0x80>>)
    IO.inspect(:unicode.characters_to_binary(<<65, 0x80, 0xFF>>, :latin1, :unicode))
    IO.inspect(:unicode.characters_to_binary([65, 128, 255], :latin1, :utf8))
    IO.inspect(:unicode.characters_to_binary([65, 256, 66], :latin1, :utf8))
    IO.inspect(:unicode.characters_to_binary("µ", :unicode, :utf8))
    IO.inspect(convert_invalid(42))
    IO.inspect(String.to_charlist("µ🦀"))
  end

  def errors do
    text =
      case System.argv() do
        ["incomplete"] -> <<65, 0xED, 0xA0>>
        ["invalid"] -> <<65, 0xED, 0xA0, 0x80>>
      end

    IO.inspect(String.to_charlist(text))
  end

  defp pair(value) do
    IO.inspect(:unicode.characters_to_binary(value))
    IO.inspect(:unicode.characters_to_list(value))
  end

  defp convert_invalid(value) do
    :unicode.characters_to_binary(value)
  rescue
    error in ArgumentError -> Exception.message(error)
  end

end
