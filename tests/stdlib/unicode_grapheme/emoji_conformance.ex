defmodule NativeEmojiGraphemeConformance do
  def main do
    Enum.each(System.argv(), &observe/1)
  end

  defp observe(encoded) do
    emoji = :binary.decode_hex(encoded)
    # UAX #29 keeps CRLF together and forces boundaries on both sides of controls.
    prefix = "\r\n"
    suffix = "\n"
    paired = :erlang.iolist_to_binary([emoji, suffix])
    surrounded = :erlang.iolist_to_binary([prefix, paired])

    case {
      matches?(emoji, [emoji], emoji, ""),
      matches?(paired, [emoji, suffix], emoji, suffix),
      matches?(surrounded, [prefix, emoji, suffix], prefix, paired)
    } do
      {true, true, true} -> IO.puts(encoded)
      stages ->
        detail = :erlang.iolist_to_binary(["grapheme mismatch for ", encoded, ": ", inspect(stages)])
        IO.puts(detail)
    end
  end

  defp matches?(input, clusters, first, rest) do
    {
      String.graphemes(input) == clusters,
      String.length(input) == length(clusters),
      String.next_grapheme(input) == {first, rest},
      String.next_grapheme_size(input) == {byte_size(first), rest}
    } == {true, true, true, true}
  end
end
