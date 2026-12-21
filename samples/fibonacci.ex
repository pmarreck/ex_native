defmodule Fibonacci do
  @max 90

  def main do
    [input] = System.argv()
    n = String.to_integer(input)

    if n >= 0 and n <= @max do
      IO.inspect(fib(n, 0, 1))
    else
      IO.puts("Enter a number from 0 to #{@max}")
    end
  end

  defp fib(0, a, _b), do: a
  defp fib(1, _a, b), do: b
  defp fib(n, a, b), do: fib(n - 1, b, a + b)
end
