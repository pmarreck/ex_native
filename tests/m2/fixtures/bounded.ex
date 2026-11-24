defmodule BoundedIntegers do
  def main do
    IO.puts(add(7, -5))
    IO.puts(add(9223372036854775807, -1))
    IO.puts(negate(-42))
    IO.puts(positive(42))
    IO.puts(abs(-42))
    IO.puts(subtract(-20, 11))
    IO.puts(multiply(-7, -9))
    IO.puts(div(53, 11))
    IO.puts(div(53, -11))
    IO.puts(div(-53, 11))
    IO.puts(div(-53, -11))
    IO.puts(rem(53, 11))
    IO.puts(rem(53, -11))
    IO.puts(rem(-53, 11))
    IO.puts(rem(-53, -11))
    IO.puts(rem(-9223372036854775808, -1))
    IO.puts(Integer.floor_div(53, 11))
    IO.puts(Integer.floor_div(53, -11))
    IO.puts(Integer.floor_div(-53, 11))
    IO.puts(Integer.floor_div(-53, -11))
    IO.puts(Integer.mod(53, 11))
    IO.puts(Integer.mod(53, -11))
    IO.puts(Integer.mod(-53, 11))
    IO.puts(Integer.mod(-53, -11))
    IO.puts(Integer.mod(33, -11))
  end

  defp add(a, b), do: a + b
  defp subtract(a, b), do: a - b
  defp multiply(a, b), do: a * b
  defp negate(a), do: -a
  defp positive(a), do: +a
end
