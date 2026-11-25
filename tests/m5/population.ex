defmodule NativePopulationFold do
  def main do
    [text] = System.argv()
    large = 123_456_789_012_345_678_901
    IO.puts(count(text, 0))
    IO.puts(count(<<>>, large))
    IO.puts(count(<<3::2, text::binary, 5::3>>, -large))
    <<_::3, middle::binary-size(byte_size(^text)), _::1>> = <<7::3, text::binary, 1::1>>
    IO.puts(count(middle, large))
    for width <- 0..17 do
      <<_::3, bits::bitstring-size(^width), _::bitstring>> = <<0xF0FCB7::24>>
      IO.puts(count(bits, 0))
      IO.puts(signed_count(bits, 0))
    end
  end

  defp count(<<>>, seed), do: seed
  defp count(<<head::1, rest::bitstring>>, seed), do: count(rest, head + seed)

  defp signed_count(<<>>, seed), do: seed
  defp signed_count(<<head::signed-1, rest::bitstring>>, seed), do: signed_count(rest, head + seed)
end
