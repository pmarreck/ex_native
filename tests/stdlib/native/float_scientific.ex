# erlang:float_to_binary/1 and float_to_list/1 built natively, compared
# with BEAM's output (flake check stdlibNative): 20 digits after the point
# in scientific notation, rounded from the float's exact binary value, with
# a signed exponent of at least two digits. Covers zeros, extremes,
# subnormals, every 37th power of two across the exponent range, and long
# multiplicative sequences, plus lists:concat/1 of a float.
defmodule NativeFloatScientific do
  def text(value), do: :erlang.float_to_binary(value)

  def powers(value, step, count) when count > 1 do
    IO.puts(text(value))
    powers(scale(value, step), step, count - 1)
  end

  def powers(value, _step, 1) do
    IO.puts(text(value))
    :ok
  end

  defp scale(value, 0), do: value
  defp scale(value, step) when step > 0, do: scale(value * 2.0, step - 1)
  defp scale(value, step), do: scale(value / 2.0, step + 1)

  def sequence(value, factor, count) when count > 0 do
    IO.puts(text(value))
    sequence(value * factor, factor, count - 1)
  end

  def sequence(_value, _factor, 0), do: :ok

  def main do
    for value <- [0.0, -0.0, 1.0, -1.0, 0.1, 0.5, 1.5, 2.5, 3.0e-5, 123_456_789.123, 1.0e100, -2.5e-10,
                  1.7976931348623157e308, 2.2250738585072014e-308, 2.2250738585072009e-308,
                  4.9406564584124654e-324, 3.141592653589793, 0.3333333333333333, 9.999999999999999e22,
                  1.0e21, 1.0e22, 1.0e23, 5.0e-324, 0.30000000000000004] do
      IO.puts(text(value))
    end

    IO.inspect(:erlang.float_to_list(1.5))
    IO.inspect(:erlang.float_to_list(-0.000123))
    IO.inspect(:lists.concat([:a, 1.5, ~c"b", 2]))
    powers(4.9406564584124654e-324, 37, 57)
    sequence(1.0, 1.37, 120)
    sequence(1.0e300, 0.31, 120)
  end
end
