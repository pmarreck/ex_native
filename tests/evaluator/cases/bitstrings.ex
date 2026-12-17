# Bitstrings: segments of every type built and matched, sizes and units,
# signedness and endianness (little-endian fields of any size), 16-bit
# floats, bitstrings that do not fill their last byte,
# strings, binary generators, and what building raises.
defmodule EvalCase.BitsBuild do
  def run do
    x = id(300)
    s = id("ab")
    label = id(:grün)

    [
      "font_#{x}:#{label}:#{id(nil)}:#{id(false)}:#{id(<<255>>)}",
      "#{id(-18_446_744_073_709_551_617)}:#{id(Example)}",
      binary_part(s, 0, 1),
      binary_part(s, 2, -2),
      binary_part(s, 2, 0),
      <<x>>,
      <<x::16>>,
      <<x::16-little>>,
      <<-x::16-signed>>,
      <<x::size(3)>>,
      <<x::size(2)-unit(4)>>,
      <<s::binary, "cd", x::32>>,
      <<1.5::float>>,
      <<1.5::float-32>>,
      <<-2.25::float-little>>,
      <<id(7)::float-32>>,
      <<s::binary-size(1)>>,
      <<1::1, 0::2, 1::1>>,
      <<1::3, s::bitstring>>,
      <<0x10FFFF::utf8, ?é::utf8, ?a::utf16, 0x1F600::utf16-little, ?z::utf32>>,
      <<"hé"::utf16, "€"::utf32-little>>,
      <<id(18_446_744_073_709_551_617)::72>>,
      <<-1::70-signed>>,
      byte_size(<<1::12>>),
      bit_size(<<1::12>>),
      is_binary(<<1::12>>),
      is_bitstring(<<1::12>>),
      <<1::4>> < <<1::5>>,
      <<1::7>> > <<255>>
    ]
  end

  defp id(x), do: x
end

defmodule EvalCase.BitsMatch do
  def run do
    [
      header(<<1, 2, 0, 5, "rest">>),
      header(<<9>>),
      overflow(<<2305843009213693952::64>>),
      sized(<<3::4, 5::6, 1::2, 7>>),
      pinned(<<7, "abcdef">>, 2),
      pinned(<<1, "a">>, 2),
      pinned(<<2, "abc">>, -1),
      pinned(<<3, "abc">>, :invalid),
      pinned(<<4, "abc">>, 18_446_744_073_709_551_616),
      signed(<<255, 254>>),
      little(<<1, 2, 3, 4>>),
      floats(<<1.5::float, 2.5::float-32>>),
      floats(<<0x7FF0000000000000::64, 0::32>>),
      utf(<<"é€😀"::utf8>>),
      utf(<<255>>),
      prefix("hello world"),
      prefix("goodbye"),
      odd(<<1::3, 2::5, 6::4>>)
    ]
  end

  defp overflow(<<n::64, data::binary-size(n)>>), do: data
  defp overflow(_), do: :no_match

  defp header(<<a, b, len::16, rest::binary>>), do: {a, b, len, rest}
  defp header(other), do: {:no, other}

  defp sized(<<n::4, m::size(n)-unit(2), tail::bits>>), do: {n, m, tail}

  defp pinned(input, n) do
    case input do
      <<n, data::binary-size(^n), rest::binary>> -> {n, data, rest}
      _ -> :no_match
    end
  end

  defp signed(<<a::signed, b::8-signed>>), do: {a, b}

  defp little(<<a::16-little, b::little-16>>), do: {a, b}

  defp floats(<<a::float, b::float-32>>), do: {a, b}
  defp floats(_), do: :not_finite

  defp utf(<<a::utf8, b::utf8, c::utf8>>), do: [a, b, c]
  defp utf(_), do: :invalid

  defp prefix(<<"hello ", name::binary>>), do: {:hello, name}
  defp prefix(_), do: :other

  defp odd(<<a::3, b::5, c::bitstring>>), do: {a, b, c, bit_size(c)}
end

defmodule EvalCase.BitsGenerate do
  def run do
    [
      for(<<c <- id("abc")>>, do: c),
      for(<<1, n <- id(<<2, 11, 1, 19>>)>>, do: n),
      for(<<a, a <- id(<<1, 2, 3, 3>>)>>, do: a),
      for(<<n, b::binary-size(n) <- id(<<1, 6, 2, 7, 8, 1>>)>>, do: b),
      for(<<c::utf8 <- id(<<65, 255, 66>>)>>, do: c),
      for(<<c::3 <- id(<<1::3, 5::3, 1::1>>)>>, do: c),
      for(tag <- [1, 2], <<^tag, v <- id(<<2, 4, 1, 9>>)>>, do: {tag, v}),
      for(<<a::4, b::4 <- id(<<0x12, 0x34>>)>>, do: {a, b}),
      for(<<c::utf8 <- id("hé!")>>, do: c),
      for(<<c <- id(<<1, 2, 3>>)>>, c > 1, do: c),
      for(<<a, b <- id(<<1, 2, 3>>)>>, do: {a, b}),
      for(<<c <- id(<<1, 2>>)>>, into: "", do: <<c + 1>>)
    ]
  end

  defp id(x), do: x
end

defmodule EvalCase.BitsRaise do
  def run do
    [
      caught(fn -> <<id(:a)>> end),
      caught(fn -> <<id("")::binary-size(id(2305843009213693952))>> end),
      caught(fn -> for(<<x <- id(:error)>>, do: x) end),
      caught(fn -> <<id(1.5)::integer>> end),
      caught(fn -> binary_part(id("ab"), 1, -2) end),
      caught(fn -> binary_part(id("ab"), 1, 2) end),
      caught(fn -> <<id(<<1::4>>)::binary>> end),
      caught(fn -> <<id("ab")::binary-size(5)>> end),
      caught(fn -> <<id(0xD800)::utf8>> end),
      caught(fn -> <<1::size(id(-1))>> end),
      caught(fn -> <<id(1.0e300)::float-32>> end)
    ]
  end

  defp caught(fun) do
    try do
      fun.()
    catch
      kind, reason -> {kind, reason}
    end
  end

  defp id(x), do: x
end

defmodule EvalCase.BitsLittleAndHalf do
  def run do
    built = [
      <<id(0x123)::12-little>>,
      <<id(0xABCDE)::20-little>>,
      <<id(0x5)::3-little>>,
      <<id(-1)::12-little>>,
      <<id(0x1FF)::9-little>>,
      <<id(1.5)::16-float>>,
      <<id(1.5)::16-float-little>>,
      <<id(65504.0)::16-float>>,
      <<id(65519.0)::16-float>>,
      <<id(65520.0)::16-float>>,
      <<id(5.960464477539063e-8)::16-float>>,
      <<id(8.940696716308594e-8)::16-float>>,
      <<id(1.0e-7)::16-float>>,
      <<id(0.1)::16-float>>,
      <<id(-2.0)::16-float>>,
      <<id(1)::16-float>>,
      <<id(1.0 + 1 / 2048)::16-float>>,
      <<id(1.0 + 3 / 2048)::16-float>>
    ]

    <<a::12-little, b::9-little-signed, c::3-little>> = id(<<0x23, 0x1::4, 0xFF, 0x1::1, 0x5::3>>)
    <<h::16-float, s::16-float, l::16-float-little>> = id(<<0x3E00::16, 0x0001::16, 0x3E00::16-little>>)

    halves =
      for bits <- [0x7C00, 0xFC00, 0x7E00, 0x7BFF, 0x8001] do
        case <<id(bits)::16>> do
          <<x::16-float>> -> {:ok, x}
          _ -> :nomatch
        end
      end

    {built, {a, b, c}, {h, s, l}, halves}
  end

  defp id(x), do: x
end
