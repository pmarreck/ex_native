defmodule Independent.Clauses do
  def main do
    IO.puts(equals(3, 3))
    IO.puts(equals(2, 3))
    IO.puts(classify(4))
    IO.puts(classify(-7))
    IO.puts(classify(0))
    IO.puts(sum([1, 2, 3], 0))
  end

  defp equals(x, x), do: true
  defp equals(_, _), do: false

  defp classify(x) when is_integer(x) and x > 0, do: :positive
  defp classify(x) when x < 0, do: :negative
  defp classify(_), do: :zero

  defp sum([], acc), do: acc
  defp sum([head | rest], acc), do: sum(rest, head + acc)
end
