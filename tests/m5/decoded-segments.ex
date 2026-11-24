defmodule NativeDecodedSegments do
  @characters <<1::1, ?é::utf8, ?𝄞::little-utf16, ?💡::big-utf32, 0::2>>
  @floats <<1::1, -1.5::little-float-16, 6.125::big-float-32, 9.5::little-float-64>>

  def main do
    <<1::1, a::utf8, b::little-utf16, c::big-utf32, 0::2>> = @characters
    IO.puts(a)
    IO.puts(b)
    IO.puts(c)
    utf8(<<0>>)
    utf8(<<0xC0, 0x80>>)
    utf8(<<0xE2, 0x82>>)
    utf8(<<"A", 0>>)
    utf16(<<0x00, 0xD8, 0x00, 0xDC>>)
    utf16(<<0x00, 0xD8>>)
    utf16(<<0x00, 0xDC>>)
    utf32(<<0x10FFFF::32>>)
    utf32(<<0x110000::32>>)
    utf32(<<0xD800::32>>)

    <<1::1, x::little-float-16, y::big-float-32, z::little-float>> = @floats
    IO.puts(x === -1.5)
    IO.puts(y === 6.125)
    IO.puts(z === 9.5)
    <<subnormal::float-16>> = <<1::16>>
    IO.puts(subnormal === 5.960464477539063e-8)
    float_field(<<32, 0x3FC00000::32>>)
    float_field(<<8, 0>>)
    float_field(<<32, 0x7FC00000::32>>)
    float_field(<<32, 0x7F800000::32>>)
    float_field(<<32, 0x3FC0::16>>)
  end

  defp utf8(<<value::utf8>>), do: IO.puts(value)
  defp utf8(_), do: IO.puts("bad utf8")
  defp utf16(<<value::little-utf16>>), do: IO.puts(value)
  defp utf16(_), do: IO.puts("bad utf16")
  defp utf32(<<value::big-utf32>>), do: IO.puts(value)
  defp utf32(_), do: IO.puts("bad utf32")

  defp float_field(<<width, value::float-size(width)>>), do: IO.puts(value === 1.5)
  defp float_field(_), do: IO.puts("bad float")
end
