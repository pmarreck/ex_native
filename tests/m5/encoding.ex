defmodule NativeBitEncoding do
  @packed <<1::1, 1.5::little-float-16, -3.25::big-float-32, 2.0::little-float-64, ?é::utf8,
            ?𝄞::little-utf16, ?💡::big-utf32, 0::2>>
  @large 0x100000000000007ABCDEF012345
  @encoded_integer <<@large::float>>

  def main do
    half_width = identity(16)
    a = identity_float(1.5)
    b = identity_float(-3.25)
    c = identity(2)
    first = identity(?é)
    second = identity(?𝄞)
    third = identity(?💡)
    data = <<1::1, a::little-float-size(half_width), b::big-float-32, c::little-float-64,
             first::utf8, second::little-utf16, third::big-utf32, 0::2>>
    IO.puts(data === @packed)
    IO.puts(<<identity(@large)::float>> === @encoded_integer)

    IO.puts(<<identity_float(1.00048828125)::float-16>> === <<0x3C00::16>>)
    IO.puts(<<identity_float(1.00146484375)::float-16>> === <<0x3C02::16>>)
    IO.puts(<<identity_float(65_520.0)::float-16>> === <<0x7C00::16>>)
    IO.puts(<<identity_float(-0.0)::float-16>> === <<0x8000::16>>)
    IO.puts(<<identity_float(5.960464477539063e-8)::float-16>> === <<1::16>>)

    mode = List.first(System.argv(), :integer)
    number = if mode === :integer, do: 3, else: 3.0
    IO.puts(<<number::float>> === <<3.0::float>>)
  end

  def invalid_float, do: <<1.0::float-size(identity(8))>>
  def invalid_scalar, do: <<identity(0xD800)::utf8>>
  defp identity(value), do: value
  defp identity_float(value), do: value
end
