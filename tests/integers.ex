defmodule Edges do
  def main do
    [s] = System.argv()
    n = String.to_integer(s)
    x = n + 1
    IO.inspect(x)
    IO.inspect(x - 1)
    IO.inspect(-x)
    IO.inspect(abs(-x))
    IO.inspect(div(-x, -1))
    IO.inspect(rem(-x, -1))
    IO.inspect(div(-x * x, 3))
    IO.inspect(rem(-x * x, 3))
    IO.inspect(x * x - 7)
    IO.inspect(x > n)
    IO.inspect(x == 9223372036854775808)
    IO.inspect(x == 9223372036854775808.0)
    IO.inspect(strict(x, 9223372036854775808.0))
    IO.inspect(x + 1 > 9223372036854775808.0)
    IO.inspect(x / 2)
    IO.puts(Integer.to_string(x * x))
  end
  defp strict(x, y), do: x === y
end
