# Bitstrings: segment types and sizes as Elixir normalizes them, the
# alignment it computes, nested bitstrings, sizes read from earlier
# segments, and the size Elixir infers for a pinned binary.
defmodule ExpanderCase.Bitstrings do
  def build(a, b, rest) do
    {<<a, b::16, rest::binary>>, <<a::size(4), b::4>>,
     <<1.5::float-32, a::little-signed-integer-size(2)-unit(8)>>}
  end

  def nested(a, bin) do
    {<<a, <<1, 2>>, bin::bitstring>>, <<(<<a>>)::binary, (<<a::1>>)::bitstring>>, <<>>}
  end

  def parse(<<len::8, data::binary-size(len), rest::bits>>), do: {data, rest}
  def parse(<<c::utf8, _::binary>>), do: c

  def pinned(prefix, bin) do
    <<^prefix::binary, rest::binary>> = bin
    rest
  end

  def strings(<<"ab", rest::binary>>), do: rest
  def strings(other), do: <<"x", other::binary, "y">>

  def units(n), do: <<n::size(2)-unit(4), n::unsigned-big-integer-size(8), n::bytes-size(1)>>
end
