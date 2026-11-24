defmodule FloatArithmetic do
  def main do
    IO.puts(1 / 2 === 0.5)
    IO.puts(0.25 + 2 === 2.25)
    IO.puts(2 - 0.25 === 1.75)
    IO.puts(0.25 - 2 === -1.75)
    IO.puts(0.25 * 2 === 0.5)
    IO.puts(2 / 0.5 === 4.0)
    IO.puts(+(value(-0.0)) === 0.0)
    IO.puts(-(value(-0.0)) === 0.0)
    IO.puts(abs(value(-0.0)) === 0.0)
    IO.puts(value(-0.0) / 2.0 === -0.0)
    IO.puts(value(5.0e-324) / 2.0 === 0.0)
    IO.puts(value(-5.0e-324) / 2.0 === -0.0)
    IO.puts(9_007_199_254_740_993 + 0.0 === 9_007_199_254_740_992.0)
  end

  defp value(number), do: number
end
