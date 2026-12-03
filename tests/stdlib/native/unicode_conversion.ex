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
    pair([[97, 98], "µ", ["🦀"]])
    pair([65, <<0xE2>>, [], [<<0x82>>, <<0xAC>>, 66]])
    pair([65, [<<0xE2>>, <<0x82>>]])
    pair([65, <<0xE2>>, [<<0x82>>, 66]])
    pair([65, [<<0xFF>>, 66], 67])
    pair([65, [0xD800, 66], 67])
    pair([65, [<<0xC0>>, <<0x80>>], 67])
    pair([65, <<0xE2>>, [<<0xFF>>, 66], 67])
    pair([[65, <<0xE2>>], [[<<0xFF>>], []], [[], 68]])
    pair([[65, <<0xE2>>], [<<0xFF, 66, 67>>]])
    pair([[65, <<0xE2>>], [<<0xFF>>]])
    pair([[65, <<0xE2, 0x82>>], [<<0xAC, 0xFF>>]])
    IO.inspect(:unicode.characters_to_binary(<<65, 0x80, 0xFF>>, :latin1, :unicode))
    IO.inspect(:unicode.characters_to_binary([65, 128, 255], :latin1, :utf8))
    IO.inspect(:unicode.characters_to_binary([65, 256, 66], :latin1, :utf8))
    IO.inspect(:unicode.characters_to_binary("µ", :unicode, :utf8))
    IO.inspect(:unicode.characters_to_binary([65, [<<128, 255>>, 66], 67], :latin1, :utf8))
    IO.inspect(:unicode.characters_to_binary([65, [256, 66], 67], :latin1, :utf8))
    IO.inspect(:unicode.characters_to_binary(<<65, 0x80, 0xFF>>, :latin1, :latin1))
    IO.inspect(:unicode.characters_to_binary([65, 128, 255], :latin1, :latin1))
    IO.inspect(:unicode.characters_to_binary([65, 256, 66], :latin1, :latin1))
    IO.inspect(:unicode.characters_to_binary("µ", :unicode, :latin1))
    IO.inspect(:unicode.characters_to_binary("µ🦀", :utf8, :latin1))
    IO.inspect(:unicode.characters_to_binary(<<"µ🦀", 0xFF>>, :utf8, :latin1))
    IO.inspect(:unicode.characters_to_binary(<<"µ", 0xC0>>, :utf8, :latin1))
    IO.inspect(:unicode.characters_to_binary([65, 256, 66], :utf8, :latin1))
    IO.inspect(:unicode.characters_to_binary([65, 256, -1], :utf8, :latin1))
    IO.inspect(:unicode.characters_to_binary([65, 1208925819614629174706176], :utf8, :latin1))
    IO.inspect(convert_latin1_invalid([65, -1]))
    IO.inspect(convert_latin1_invalid([65, -1208925819614629174706176]))
    IO.inspect(convert_invalid(42))
    IO.inspect(invalid_binary([:not_chardata]))
    IO.inspect(invalid_binary([65, [1.25]]))
    IO.inspect(invalid_binary([65, <<0xFF>>, [{:not_chardata}]]))
    IO.inspect(invalid_binary([65, -1, %{not: :chardata}]))
    IO.inspect(invalid_list([65, <<0xE2>>, [:not_chardata]]))
    IO.inspect(invalid_list([65, <<0xFF>>, [66, :not_chardata, 67]]))
    IO.inspect(public_list_string([65, [66]]))
    IO.inspect(public_list_string([65, [:not_chardata]]))
    IO.inspect(public_list_chars([65, [66]]))
    IO.inspect(public_list_chars([65, [<<0xFF>>, :not_chardata]]))
    for choice <- [:bad_data, :bad_byte, :truncated, :bad_integer, :valid] do
      value = case choice do
        :bad_data -> [65, [:not_chardata]]
        :bad_byte -> [65, [<<0xFF>>, 66]]
        :truncated -> [65, [<<0xE2>>]]
        :bad_integer -> [65, [-1, 66]]
        :valid -> [65, [66]]
      end

      IO.inspect(public_mixed_string(value))
      IO.inspect(public_mixed_chars(value))
    end
    case :unicode.characters_to_binary([65, [<<0xFF>>, 66], 67]) do
      {:error, "A", rest} ->
        IO.inspect({hd(hd(rest)), hd(tl(rest)), tl(tl(rest))} === {<<0xFF>>, 67, []})
    end

    for choice <- [:valid, :invalid] do
      input = case choice do
        :valid -> [65, [66]]
        :invalid -> [65, [:not_chardata]]
      end

      IO.inspect(invalid_binary(input))
      IO.inspect(invalid_list(input))
    end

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

  defp convert_latin1_invalid(value) do
    :unicode.characters_to_binary(value, :utf8, :latin1)
  rescue
    error in ArgumentError -> Exception.message(error)
  end

  defp invalid_binary(value) do
    :unicode.characters_to_binary(value) === "AB"
  rescue
    error in ArgumentError -> Exception.message(error)
  end

  defp invalid_list(value) do
    :unicode.characters_to_list(value) === [65, 66]
  rescue
    error in ArgumentError -> Exception.message(error)
  end

  defp public_list_string(value) do
    List.to_string(value) === "AB"
  rescue
    error in ArgumentError -> Exception.message(error)
  end

  defp public_list_chars(value) do
    List.to_charlist(value) === [65, 66]
  rescue
    error in ArgumentError -> Exception.message(error)
  end

  defp public_mixed_string(value) do
    List.to_string(value) === "AB"
  rescue
    error in ArgumentError -> Exception.message(error)
    error in UnicodeConversionError -> {error.encoded, Exception.message(error)}
  end

  defp public_mixed_chars(value) do
    List.to_charlist(value) === [65, 66]
  rescue
    error in ArgumentError -> Exception.message(error)
    error in UnicodeConversionError -> {error.encoded, Exception.message(error)}
  end

end
