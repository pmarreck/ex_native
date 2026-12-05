defmodule NativeGraphemeRuleConformance do
  def main do
    [path] = System.argv()
    {:ok, contents} = :file.read_file(path)
    rows = :binary.split(contents, "\n", [:global, :trim])
    Enum.each(rows, &observe/1)
  end

  defp observe(encoded) do
    input = :binary.decode_hex(encoded)
    [first | _] = clusters = String.graphemes(input)
    size = byte_size(first)
    rest = :erlang.binary_part(input, size, byte_size(input) - size)

    value =
      case {
        String.length(input) == length(clusters),
        String.next_grapheme(input) == {first, rest},
        String.next_grapheme_size(input) == {size, rest}
      } do
        {true, true, true} -> Enum.map_join(clusters, ",", &:binary.encode_hex/1)
        _ -> "inconsistent grapheme APIs"
      end

    IO.puts(:erlang.iolist_to_binary([encoded, "\t", value]))
  end
end
