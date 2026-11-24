defmodule NativeBitSlices do
  @unaligned <<1::1, 65, 66, 67, 0::7>>
  @bitstring <<1::1, 65, 66>>
  @sized <<2, 65, 66, 67, 68>>

  def main do
    <<1::1, word::binary-size(3), 0::7>> = @unaligned
    IO.puts(word)
    IO.puts(word === "ABC")
    take(word)
    take(List.first(System.argv(), ""))

    <<1::1, tail::binary>> = @bitstring
    IO.puts(tail)
    IO.puts(bit_size(tail))
    read_sized(@sized)
    read_sized(<<0, 66>>)
    read_sized(<<2, 65>>)
    read_sized(<<3, 65, 66, 67>>)
    read_sized(<<>>)
    read_pinned(@sized, 2)
    read_pinned(@sized, -1)
    read_unit(@bitstring)
    read_unit(<<1::1, 65>>)
    read_unit(<<1::1>>)
  end

  def edge_sizes do
    read_pinned(@sized, 2)
    read_pinned(@sized, 9_223_372_036_854_775_808)
    read_pinned(@sized, 36_893_488_147_419_103_232)
  end

  def size_expressions do
    read_computed(<<2, "ABC">>, 1)
    read_computed(<<0, "ABC">>, 1)
    read_computed(<<3, "ABC">>, 2)
    read_computed(<<2, "ABC">>, 2)
    read_pinned(@sized, List.first(System.argv(), 2))
  end

  defp read_computed(payload, extra) do
    case payload do
      <<divisor, piece::binary-size(div(4, divisor) + ^extra)>> -> IO.puts(piece)
      _ -> IO.puts("size mismatch")
    end
  end

  defp take(<<head, tail::binary>>) do
    IO.puts(head)
    IO.puts(tail)
  end

  defp take(_), do: IO.puts("empty")

  defp read_sized(payload) do
    case payload do
      <<length, piece::binary-size(length), last, rest::binary>> ->
        IO.puts(piece)
        IO.puts(last)
        IO.puts(rest)

      _ ->
        IO.puts("size mismatch")
    end
  end

  defp read_pinned(payload, size) do
    case payload do
      <<2, piece::binary-size(^size), _::binary>> -> IO.puts(piece)
      _ -> IO.puts("size mismatch")
    end
  end

  defp read_unit(payload) do
    case payload do
      <<1::1, tail::binary-unit(16)>> -> IO.puts(tail)
      _ -> IO.puts("unit mismatch")
    end
  end
end
