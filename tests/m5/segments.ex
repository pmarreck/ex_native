defmodule BitWidthFixtures do
  import Bitwise

  defmacro check_widths do
    checks =
      for width <- Enum.to_list(0..16) ++ [32, 64],
          offset <- 0..7,
          order <- [:big, :little],
          sign <- [:signed, :unsigned],
          width < 64 or sign == :signed do
        pad = if rem(width + offset, 8) == 0, do: 1, else: 0
        prefix = (1 <<< offset) - 1

        expected =
          cond do
            width == 0 -> 0
            sign == :signed -> -(1 <<< (width - 1)) + div(1 <<< (width - 1), 3)
            true -> (1 <<< width) - 1 - div(1 <<< width, 3)
          end

        packed =
          case order do
            :big -> <<prefix::size(offset), expected::big-size(width), 0::size(pad)>>
            :little -> <<prefix::size(offset), expected::little-size(width), 0::size(pad)>>
          end

        spec = {:-, [], [{:-, [], [{order, [], nil}, {sign, [], nil}]}, {:size, [], [width]}]}

        quote do
          case unquote(Macro.escape(packed)) do
            <<_::size(unquote(offset)), result::unquote(spec), _::size(unquote(pad))>> ->
              IO.puts(result === unquote(expected))
          end
        end
      end

    quote do
      unquote_splicing(checks)
    end
  end
end

defmodule NativeBitFields do
  require BitWidthFixtures
  @packed <<5::3, -1234::little-signed-12>>
  @truncated <<7::3>>
  @trailing <<5::3, -1234::little-signed-12, 0::2>>
  @wide <<1::1, -9_223_372_036_854_775_808::signed-64>>

  def widths, do: BitWidthFixtures.check_widths()

  def main do
    IO.puts(@packed === <<5::3, -1234::little-signed-12>>)
    IO.puts(@packed !== @trailing)
    read_bits(@packed)
    read_bits(@truncated)
    read_bits(@trailing)

    case @wide do
      <<1::1, number::signed-64>> -> IO.puts(number)
    end

    read_bytes(List.first(System.argv(), ""))
  end

  defp read_bits(payload) do
    case payload do
      <<prefix::3, number::little-signed-12>> ->
        IO.puts(prefix)
        IO.puts(number)

      _ ->
        IO.puts("bit mismatch")
    end
  end

  defp read_bytes(payload) do
    case payload do
      <<empty::0>> ->
        IO.puts(empty)

      <<number::size(2)-unit(4)>> ->
        IO.puts(number)

      <<prefix::3, number::little-12, last::1>> ->
        IO.puts(prefix)
        IO.puts(number)
        IO.puts(last)

      _ ->
        IO.puts("binary mismatch")
    end
  end
end
