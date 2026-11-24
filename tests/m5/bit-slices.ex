defmodule NativeBitstringSlices do
  @partial_head <<3::4, 5::3, "AB">>
  @partial_tail <<8::4, "A", 1::3>>
  @empty_head <<0::4, 1::1>>

  def main do
    describe(@partial_head)
    describe(@partial_tail)
    describe(@empty_head)
    describe(<<7::4, 5::3>>)
    <<_::4, slice::bitstring-size(3), _::bitstring>> = @partial_head
    IO.puts(slice === <<5::3>>)
    IO.puts(slice !== <<6::3>>)
    IO.puts(slice !== <<5::4>>)
  end

  defp describe(payload) do
    case payload do
      <<len::4, first::bitstring-size(len), tail::bitstring>> ->
        IO.puts(is_binary(first))
        IO.puts(is_bitstring(first))
        IO.puts(bit_size(first))
        IO.puts(byte_size(first))
        IO.puts(first === "A")
        IO.puts(first === <<5::3>>)
        IO.puts(is_binary(tail))
        IO.puts(bit_size(tail))
        IO.puts(tail === <<1::3>>)

        case tail do
          <<65, suffix::binary>> -> IO.puts(suffix)
          <<1::1, _::bitstring>> -> IO.puts("one bit")
          _ -> IO.puts("other tail")
        end

      _ ->
        IO.puts("size mismatch")
    end
  end
end
