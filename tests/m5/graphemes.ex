defmodule NativeGraphemes do
  def main do
    input = List.first(System.argv(), "e\u0301")
    IO.puts(String.length(input))
    IO.puts(byte_size(input))

    samples = ["", <<0>>, "\r\n", "é", "e\u0301", "👩🏽‍🚒", "🇺🇸🇨",
               <<0xE2, 0x82>>, <<0xFF, 0x61, 0xCC, 0x81>>, "\u0915\u094D\u0937"]

    for sample <- samples do
      IO.puts(String.length(sample))
    end

    :ok
  end

  def big do
    IO.puts(String.length("a\r\n") + 9223372036854775808)
  end

  def slices do
    input = List.first(System.argv(), "e\u0301Z")
    pieces = String.graphemes(input)
    IO.puts(length(pieces))
    IO.puts(String.first(input) === List.first(pieces))

    case String.next_grapheme(input) do
      {first, rest} ->
        IO.puts(byte_size(first))
        IO.puts(byte_size(rest))
        IO.puts(String.next_grapheme_size(input) === {byte_size(first), rest})
      nil ->
        IO.puts("empty")
        IO.puts(String.next_grapheme_size(input) === nil)
    end

    case String.last(input) do
      tail when is_binary(tail) -> IO.puts(byte_size(tail))
      nil -> IO.puts("empty last")
    end

    IO.puts(String.graphemes(<<0xE2, 0x82, 0x20, "e\u0301">>) ===
              [<<0xE2>>, <<0x82>>, " ", "e\u0301"])
    <<_::1, unaligned::binary>> = <<1::1, "e\u0301Z"::binary>>
    IO.puts(String.next_grapheme(unaligned) === {"e\u0301", "Z"})
  end
end
