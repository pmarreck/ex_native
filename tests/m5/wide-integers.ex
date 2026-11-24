defmodule NativeWideBitIntegers do
  @unsigned 0xFEDCBA9876543210FEDCBA987
  @negative -0x76543210FEDCBA9876543210AB
  @big <<1::3, @unsigned::unsigned-big-100, @negative::signed-big-105>>
  @little <<1::3, @unsigned::unsigned-little-100, @negative::signed-little-105>>
  @dynamic <<75, 1::3, 0x3567890ABCDEF012345::little-75, 1::1>>
  @negative_dynamic <<75, 1::3, -0x3567890ABCDEF012345::little-signed-75, 1::1>>

  def main do
    <<1::3, big::unsigned-big-100, signed_big::signed-big-105>> = @big
    IO.puts(big === @unsigned)
    IO.puts(signed_big === @negative)
    <<1::3, little::unsigned-little-100, signed_little::signed-little-105>> = @little
    IO.puts(little === @unsigned)
    IO.puts(signed_little === @negative)

    <<wide::64>> = <<0xFEDCBA9876543210::64>>
    IO.puts(wide)

    read(@dynamic)
    read(@negative_dynamic)
    read(<<0, 1::3, 1::1>>)
    read(<<1, 1::3, 1::1, 1::1>>)
    read(<<75, 1::3, 1::1>>)
    read(<<0, 1::3, 1::1, 0::1>>)

    value = List.first(System.argv(), "")
    case value do
      <<native::native-16>> -> IO.puts(native)
      _ -> IO.puts("not two bytes")
    end
  end

  def skip do
    <<_::208>> = @big
    IO.puts("wide match")
  end

  defp read(payload) do
    case payload do
      <<width, 1::3, number::little-signed-size(width), 1::1>> -> IO.puts(number)
      _ -> IO.puts("mismatch")
    end
  end
end
