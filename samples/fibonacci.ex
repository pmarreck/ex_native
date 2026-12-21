defmodule Fibonacci do
  def main do
    [input] = System.argv()
    n = String.to_integer(input)

    if n >= 0 and n <= 90 do
      IO.inspect(fib(n, 0, 1))
    else
      IO.puts("Enter a number from 0 to 90")
    end
  end

  defp fib(0, a, _b), do: a
  defp fib(n, a, b), do: fib(n - 1, b, a + b)
end
