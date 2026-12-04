defmodule UnicodeImproperContract do
  def main do
    show([65, <<0xE2>> | <<0x82, 0xAC, 66>>])
    show([65, <<0xE2>> | <<0x82>>])
    show([65 | <<0xFF, 66>>])
    show([65 | <<0xC3>>])
    show([65, <<0xFF>> | "BC"])
    show([65, 0xDFFF | "BC"])
    show([65, <<0xE2>> | :bad_tail])
    show([65, <<0xFF>> | 42])
    show([65, <<0xE2>> | <<0xFF>>])
    show([65, <<0xE2>> | <<0xFF, 66>>])
    show([65, <<0xE2>>, 66 | "C"])
    show([65, <<0xE2>>, [66] | "C"])
    show([65, [<<0xE2>>, [66], "C"] | "D"])
    show([65, <<0xE2>>, <<0x82>> | ""])
    show([[65 | <<0xFF>>], 66])
    show([[65 | <<0xFF>>]])
    show([[[65 | <<0xFF>>], 66], 67])
    show([[65 | <<0xFF>>], 66 | "C"])
    show([[65 | <<0xFF>>] | "B"])
    show([[65, <<0xFF>> | "B"], 67])
    show([[[65 | <<0xFF>>], 66 | "C"], 68 | "E"])
    show([[65 | <<0xE2>>], <<0x82, 0xAC>>, 66])
    show([[65 | <<0xE2>>] | <<0x82, 0xAC, 66>>])
    show([[65, <<0xE2>> | ""] | <<0x82, 0xAC, 66>>])
    show([[65 | <<0xE2>>] | <<0xFF, 66>>])
    show([65, [<<0xE2>> | <<0xFF, 66>>], 67])
    show([[65 | <<0xE2>>], [66, 67 | "D"]])
    show([<<0xFF>>, [65 | :bad_tail], 66])
    show([[65 | <<0xFF>>] | :bad_tail])
    IO.inspect(:unicode.characters_to_binary([65, 0xC9 | <<0xE9, 66>>], :latin1, :utf8))
    show_public([65, <<0xE2>> | <<0x82, 0xAC, 66>>])
    show_public([65, <<0xFF>> | "BC"])
    show_public([65, <<0xE2>> | <<0x82>>])
    show_public([65 | :bad_tail])
    show_public([[65 | <<0xE2>>], <<0x82, 0xAC>>, 66])
    show_public([[[65 | <<0xFF>>], 66 | "C"], 68 | "E"])
    show_public([<<0xFF>>, [65 | :bad_tail], 66])
    observe_public(fn -> String.to_charlist("A€") end)
    observe_public(fn -> String.to_charlist(<<65, 0xDF, 0xFF>>) end)
    observe_public(fn -> String.to_charlist(<<65, 0xC3>>) end)

    [mode] = System.argv()
    tail =
      case mode do
        "valid" -> "fine"
        "malformed" -> <<0xFF>>
        _ -> :bad_tail
      end

    show([65 | tail])
    show_public([65 | tail])
  end

  def string_bare, do: String.to_charlist("A€")

  defp show(data) do
    observe(fn -> :unicode.characters_to_binary(data) end)
    observe(fn -> :unicode.characters_to_list(data) end)
  end

  defp show_public(data) do
    observe_public(fn -> IO.chardata_to_string(data) end)
    observe_public(fn -> List.to_string(data) end)
    observe_public(fn -> List.to_charlist(data) end)
  end

  defp observe(fun) do
    IO.inspect(fun.())
  rescue
    error in ArgumentError -> IO.inspect({error.__struct__, Exception.message(error)})
  end

  defp observe_public(fun) do
    IO.inspect(fun.())
  rescue
    error in ArgumentError -> IO.inspect({error.__struct__, Exception.message(error)})
    error in UnicodeConversionError -> IO.inspect({error.__struct__, error.encoded, Exception.message(error)})
  end
end
