defmodule NativeBitConstruction do
  @large 0x123456789ABCDEF0123456789
  @wide <<1::1, @large::little-101, -@large::big-79>>

  def main do
    text = List.first(System.argv(), "AB")
    width = byte_size(text) + 5
    number = identity(-73)
    packet = <<1::1, number::little-size(width), text::binary, 0::2>>
    <<1::1, decoded::little-signed-size(^width), rest::binary-size(byte_size(^text)), 0::2>> = packet
    IO.puts(decoded)
    IO.puts(rest)

    wide = identity(@large)
    built = <<1::1, wide::little-101, -wide::big-79>>
    IO.puts(built === @wide)
    IO.puts(<<wide::0>> === <<>>)
    IO.puts(<<text::binary-size(0)>> === <<>>)
    buffer_prefixes(text)
  end

  defp buffer_prefixes(text) do
    shared = for _ <- [0], into: "", do: text
    saved = binary_part(shared, 0, byte_size(text))
    extended = shared <> "!"
    partial = <<shared::binary, 5::3>>

    IO.puts(shared === text and saved === text)
    IO.puts(extended === text <> "!")
    IO.puts(partial === <<text::binary, 5::3>>)

    temporary = (for _ <- [0], into: "", do: text) <> "!"
    IO.puts(temporary === extended)

    unit_checked =
      try do
        <<identity("A")::binary-unit(16)>>
      rescue
        ArgumentError -> :checked
      end
    IO.puts(unit_checked === :checked)
  end

  def negative do
    <<value()::size(size(-1))>>
  end

  def short do
    bytes = List.first(System.argv(), "A")
    <<bytes::binary-size(3)>>
  end

  def invalid_unit do
    bits = identity(<<3::2>>)
    <<bits::binary>>
  end

  defp identity(value), do: value

  defp value do
    IO.puts("value")
    65
  end

  defp size(value) do
    IO.puts("size")
    value
  end
end
