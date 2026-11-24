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

  def pinned_prefixes do
    prefix = List.first(System.argv(), "é")
    text = <<prefix::binary, "rest">>
    <<1::1, payload::binary-size(byte_size(^text)), 0::7>> = <<1::1, text::binary, 0::7>>

    IO.puts(binary_prefix(payload, prefix))
    IO.puts(concat_prefix(payload, prefix))
    IO.puts(binary_prefix(payload, "wrong"))
    IO.puts(concat_prefix(payload, "wrong"))

    <<key::bitstring-size(3), _::bitstring>> = <<5::3, 0::1>>
    IO.puts(bits_prefix(<<5::3, 3::2>>, key))
    IO.puts(bits_prefix(<<4::3, 3::2>>, key))
    IO.puts(bits_prefix(<<5::3>>, key))
    IO.puts(bits_prefix(<<5::3, 3::2>>, payload))
  end

  def parts do
    <<1::1, word::binary-size(3), 0::7>> = @unaligned
    IO.puts(binary_part(observed("input", word), observed("start", 1), observed("length", 2)))
    IO.puts(:erlang.binary_part(word, bounds(3, -2)))
    IO.puts(binary_part(word, 3, 0) === "")
    IO.puts(binary_part(<<0, 255, 128>>, 1, 2) === <<255, 128>>)

    IO.puts(guarded_part(word, 3, -2))
    IO.puts(guarded_part(word, 4, -2))
    IO.puts(guarded_part(word, 0, -1))

    <<66, value>> = binary_part(word, 1, 2)
    IO.puts(value)
  end

  def invalid_part do
    case List.first(System.argv(), "length") do
      "position" -> binary_part("ABC", 4, -2)
      "negative" -> binary_part("ABC", -1, 0)
      "pair-position" -> :erlang.binary_part("ABC", bounds(4, -2))
      "pair-length" -> :erlang.binary_part("ABC", bounds(1, 3))
      "wide-position" -> :erlang.binary_part("ABC", bounds(36_893_488_147_419_103_232, 0))
      "wide-negative" -> :erlang.binary_part("ABC", bounds(-36_893_488_147_419_103_232, 0))
      "wide-length" -> binary_part("ABC", 0, 36_893_488_147_419_103_232)
      "minimum-length" -> binary_part("ABC", 0, -9_223_372_036_854_775_808)
      _ -> binary_part("ABC", 1, 3)
    end
  end

  defp observed(label, value) do
    IO.puts(label)
    value
  end

  defp bounds(position, length), do: {position, length}

  defp binary_prefix(payload, prefix) do
    case payload do
      <<^prefix::binary, tail::binary>> -> tail
      _ -> "miss"
    end
  end

  defp concat_prefix(payload, prefix) do
    case payload do
      ^prefix <> tail -> tail
      _ -> "miss"
    end
  end

  defp bits_prefix(payload, prefix) do
    case payload do
      <<^prefix::bitstring, tail::bitstring>> -> bit_size(tail)
      _ -> :miss
    end
  end

  defp guarded_part(word, position, length) when binary_part(word, position, length) === "BC",
    do: :matched

  defp guarded_part(_, _, _), do: :guard_mismatch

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
