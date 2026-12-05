defmodule NativeNestedGraphemeContract do
  def main do
    samples = [
      "",
      "ab",
      "µz",
      "€z",
      "🦀z",
      "àz",
      "👩🏽‍💻z",
      "🇦🇿🇦z",
      "\r\nz",
      "한z",
      "\u0600àz",
      "क्‍षz",
      "👾\u0903\u200D👾",
      <<255, 97>>,
      <<226, 130, 97>>,
      <<240, 159, 166>>,
      <<224, 128, 128>>,
      <<237, 160, 128>>,
      <<"a", 255>>,
      <<"à", 255>>,
      <<"👾", 255>>,
      <<"©", 255>>,
      <<"👾\u200D", 255>>,
      <<"🇿", 255>>,
      <<"🇦🇿", 255>>,
      <<"한", 255>>,
      <<"क्‍ष", 255>>,
      <<"\u0600", 255>>
    ]

    for bytes <- samples, offset <- %Range{first: 0, last: byte_size(bytes), step: 1} do
      <<first::binary-size(^offset), rest::binary>> = bytes
      show(:flat, [first, rest])
      show(:nested, [[first], [[], [rest]]])
      show(:kept_tail, [[first, rest], [], ["tail", "keep"]])
      show(:integers_after, [[[first, ""], rest], [97, 98], "tail"])
    end

    show(:clusters, [[97], [0x0300], [122, 119]])
    show(:binary_cells, [["a"], ["̀z"]])
    show(:remains_nested, [[65, 66], [[], ["tail"]]])
    show(:negative_first, [[[-1]], "tail"])
    show(:too_large, [[[0x110000]]])
    show(:malformed_after_control, [[0], <<255>>, ["tail"]])
    show(:negative_after_extend, [[?a], [0x0301, -1], ["tail"]])
    show(:invalid_after_prepend, [[0x0600, 0x0600], [<<255>>]])
    show(:scalar_surrogate, [[[0xD800]], "tail"])
    show(:latin1_before_nested, [65, [66, 67], ["tail"]])
    show(:latin1_before_empties, [65, [[], [[]]]])
    show(:latin1_before_combining, [97, [[0x0301], ["k"]], ["tail"]])
    show(:latin1_pictograph, [0x00A9, [0x0301], [<<255>>], ["tail"]])
    entries()
    IO.puts("complete")
  end

  def bare do
    :string.next_grapheme([[?a], [0x0300], [?z, ?w]])
  end

  defp entries do
    emit({:string_next_grapheme, :string.next_grapheme([[?a], [0x0300], [?z, ?w]])})
    emit({:string_next_grapheme, :string.next_grapheme([["a"], ["̀z"]])})
    emit({:string_next_grapheme, :string.next_grapheme([[<<0xE2>>], [<<0x82, 0xAC>>]])})
    emit({:string_next_grapheme, :string.next_grapheme("àz")})
    emit({:string_next_grapheme, :string.next_grapheme([?a, 0x0300, ?z])})
    emit({:string_next_codepoint, :string.next_codepoint([[], [["€z"]]])})
    emit({:string_next_codepoint, :string.next_codepoint([?a, <<255>>])})
  end

  defp show(label, input) do
    emit({label, input, collect(input)})
  end

  defp emit(value),
    do: IO.puts(inspect(value, charlists: :as_lists, binaries: :as_binaries, limit: :infinity))

  defp collect(input) do
    :unicode_util.gc(input)
  catch
    :error, reason -> {:raised, reason}
  end
end
