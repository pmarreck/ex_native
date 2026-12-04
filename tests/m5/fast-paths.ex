defmodule NativeBinaryFastPaths do
  def main do
    data = <<0xA5, 0x5A, 0xFF, 0x00, 0x80, 0x7F, 0x01, 0xFE, 0x12, 0x34, 0x56, 0x78, 0x9A, 0xBC, 0xDE, 0xF0, 0x11>>
    for skip <- 0..7 do
      view = skip(skip, data)
      IO.inspect({skip, bit_size(view), widths_be(view), widths_le(view), signed(view)})
    end

    # Fields at the very end of the binary, where a wide window would overrun.
    tail = <<1, 2, 3, 4, 5>>
    IO.inspect({ends(tail), ends(<<9, 8>>), ends(<<>>)})
    <<_::3, shifted_tail::binary-size(16), _::5>> = data
    IO.inspect({trailing_fields(data), trailing_fields(shifted_tail)})
    <<_::3, odd::bitstring-size(30), _::7>> = <<255, 254, 253, 252, 251>>
    IO.inspect({bit_size(odd), widths_be(odd), widths_le(odd)})
    for skip <- 0..7, do: IO.inspect({skip, fused(skip(skip, data)), fused(skip(skip, <<255, 255, 255, 255, 255, 255, 255, 255, 255>>))})
  end

  # Adjacent fixed fields, signed and unsigned, with a gap and with a span of
  # exactly 56 bits, which share one window load.
  defp fused(<<a::8, b::signed-16, c::signed-8, _::5, d::3, e::24, f::signed-1, g::7, rest::bitstring>>),
    do: {:wide, a, b, c, d, e, f, g, bit_size(rest)}

  defp fused(<<a::4, b::signed-4, c::16, d::signed-32, _::bitstring>>), do: {:narrow, a, b, c, d}
  defp fused(<<a::56, _::bitstring>>), do: {:span, a}
  defp fused(<<a::signed-3, b::signed-5, _::bitstring>>), do: {:pair, a, b}
  defp fused(_), do: :short

  defp skip(0, d), do: d
  defp skip(1, <<_::1, v::bitstring>>), do: v
  defp skip(2, <<_::2, v::bitstring>>), do: v
  defp skip(3, <<_::3, v::bitstring>>), do: v
  defp skip(4, <<_::4, v::bitstring>>), do: v
  defp skip(5, <<_::5, v::bitstring>>), do: v
  defp skip(6, <<_::6, v::bitstring>>), do: v
  defp skip(7, <<_::7, v::bitstring>>), do: v

  defp widths_be(<<a::size(1), b::size(7), c::size(9), d::size(17), e::size(24), f::size(33), g::size(56), _::bitstring>>),
    do: {a, b, c, d, e, f, g}
  defp widths_be(<<a::size(1), b::size(7), c::size(9), d::size(17), e::size(24), _::bitstring>>), do: {a, b, c, d, e}
  defp widths_be(<<a::size(1), b::size(7), c::size(9), _::bitstring>>), do: {a, b, c}
  defp widths_be(<<a::size(5), _::bitstring>>), do: {a}
  defp widths_be(_), do: :short

  defp widths_le(<<a::little-size(8), b::little-size(16), c::little-size(24), d::little-size(32), e::little-size(48), f::little-size(56), _::bitstring>>),
    do: {a, b, c, d, e, f}
  defp widths_le(<<a::little-size(8), b::little-size(16), c::little-size(24), _::bitstring>>), do: {a, b, c}
  defp widths_le(<<a::little-size(8), _::bitstring>>), do: {a}
  defp widths_le(_), do: :short

  defp signed(<<a::signed-size(3), b::signed-size(13), c::signed-size(32), d::signed-size(56), _::bitstring>>),
    do: {a, b, c, d}
  defp signed(<<a::signed-size(3), b::signed-size(13), _::bitstring>>), do: {a, b}
  defp signed(_), do: :short

  defp ends(<<a, b, c, d, e>>), do: {:five, a + b + c + d + e}
  defp ends(<<a::56, _::bitstring>>), do: {:wide, a}
  defp ends(<<a::16>>), do: {:two, a}
  defp ends(<<a::big-signed-size(24), _::bitstring>>), do: {:three, a}
  defp ends(<<>>), do: :empty
  defp ends(_), do: :other

  defp trailing_fields(<<_::binary-size(10), a::little-24, b::big-signed-24, rest::binary>>),
    do: {a, b, rest}

  def literals do
    packet = :binary.copy(<<"AB", 3, "CD", 7, "EF", 255, 1>>, 3)
    IO.inspect({tags(packet, 0), tags(<<"AB", 1, "ZZ", 4>>, 0), tags(<<"AB", 1, "C">>, 0), tags(<<>>, 0)})
    <<_::5, shifted::bitstring-size(72), _::3>> = <<0::5, "AB", 9, "CD", 2, "AB", 1, 0::3>>
    IO.inspect({bit_size(shifted), tags_bits(shifted, 0)})
    # The subject binary must survive its own matching and later reuse.
    shared = <<"AB", 5, "AB", 6>>
    IO.inspect({tags(shared, 0), tags(shared, 100), shared, byte_size(shared)})
  end

  defp tags(<<>>, sum), do: sum
  defp tags(<<"AB", value, tail::binary>>, sum), do: tags(tail, sum + value)
  defp tags(<<"CD", value, tail::binary>>, sum), do: tags(tail, sum + value + 4)
  defp tags(<<"EF", value, other, tail::binary>>, sum), do: tags(tail, sum + value * other)
  defp tags(<<_, tail::binary>>, sum), do: tags(tail, sum - 1)

  defp tags_bits(<<>>, sum), do: sum
  defp tags_bits(<<"AB", value, tail::bitstring>>, sum), do: tags_bits(tail, sum + value)
  defp tags_bits(<<"CD", value, tail::bitstring>>, sum), do: tags_bits(tail, sum + value + 4)
  defp tags_bits(<<_, tail::bitstring>>, sum), do: tags_bits(tail, sum - 1)

  def appends do
    base = build(10, <<>>)
    left = base <> <<1, 2>>
    right = <<base::binary, 3::16>>
    again = build(5, base)
    IO.inspect({base, left, right, again, base})
    <<_, rest::binary>> = base
    IO.inspect({rest, <<rest::binary, 7>>, rest, <<rest::binary, 8>>})
    IO.inspect({build_little(3, base), build_little(2, rest), base, rest})
    odd = <<base::binary, 5::3>>
    IO.inspect({odd, bit_size(odd), <<odd::bitstring, 1::5>>})
    IO.inspect({build(0, <<>>), build(1, <<>>), <<>> <> <<>>, byte_size(build(4096, <<>>))})
    IO.inspect(fold(build(1000, <<>>), 0))
    big = :binary.copy(<<255, 255, 255, 255, 255, 255, 255, 255>>, 5)
    IO.inspect({fold64(big, 0), fold64(<<big::binary, 1, 2>>, 0)})
    negative = <<-1::signed-16, 255, 128>>
    IO.inspect({negative, <<negative::binary, -2::signed-16>>, fold_signed(<<negative::binary, -2::signed-16>>, 0)})
    IO.inspect(aligned_fields(<<9, 8>>, 300, -3, 0x1_2345_6789_ABCD, -1))
    IO.inspect(aligned_fields(<<>>, 255, -128, 0, 0xFFFF_FFFF_FFFF_FFFF))
    wide = 1_180_591_620_717_411_303_424 + 12345
    IO.inspect({<<7, wide::72>>, <<7, wide::little-72>>, <<7, -wide::signed-72>>, <<7, wide::64>>})
    IO.inspect({build_wide(2, <<>>, wide), build_wide(2, <<9>>, -wide)})
    # An aligned append after an unaligned one must still place its bits.
    IO.inspect({<< <<1::3>>::bitstring, 5::5, 0xABCD::16 >>, << <<1::4>>::bitstring, 0xABCD::16, 3::4 >>})
  end

  # Appends whole-byte integers of each width and byte order, including values
  # that do not fit the field and negative values.
  defp aligned_fields(prefix, a, b, c, d) do
    {
      <<prefix::binary, a::8, b::8, c::8, d::8>>,
      <<prefix::binary, a::16, b::16, c::16, d::16>>,
      <<prefix::binary, a::little-16, b::little-signed-16, c::little-24, d::little-24>>,
      <<prefix::binary, a::32, b::signed-32, c::little-32, d::little-signed-32>>,
      <<prefix::binary, a::56, b::56, c::little-56, d::little-56>>,
      <<prefix::binary, a::64, b::signed-64, c::little-64, d::little-signed-64>>,
      <<prefix::binary, a::40, b::little-40, c::48, d::little-48>>
    }
  end

  defp build(0, packet), do: packet
  defp build(n, packet), do: build(n - 1, <<packet::binary, rem(n * 257, 65536)::16>>)

  defp build_little(0, packet), do: packet
  defp build_little(n, packet), do: build_little(n - 1, <<packet::binary, (-n * 257)::little-signed-24>>)

  defp build_wide(0, packet, _value), do: packet
  defp build_wide(n, packet, value), do: build_wide(n - 1, <<packet::binary, value::little-64>>, value)

  defp fold(<<>>, sum), do: sum
  defp fold(<<value::16, tail::binary>>, sum), do: fold(tail, sum + value)
  defp fold(<<_, tail::binary>>, sum), do: fold(tail, sum + 1)

  defp fold64(<<>>, sum), do: sum
  defp fold64(<<value::64, tail::binary>>, sum), do: fold64(tail, sum + value)
  defp fold64(<<value, tail::binary>>, sum), do: fold64(tail, sum + value)

  defp fold_signed(<<>>, sum), do: sum
  defp fold_signed(<<value::signed-16, tail::binary>>, sum), do: fold_signed(tail, sum + value)
  defp fold_signed(<<value, tail::binary>>, sum), do: fold_signed(tail, sum + value)
end
