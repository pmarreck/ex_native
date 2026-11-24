defmodule NativeComprehensions do
  def main do
    input = [{:ok, 2}, {:skip, 8}, {:ok, 5}, {:ok, 1}, {:ok, 5}]
    result = for {:ok, value} when value > 1 <- input, keep(value), do: value
    IO.puts(result === [5, 5])

    source = List.first(System.argv(), "skip")
    selected = for word <- System.argv(), word !== source, do: word
    IO.puts(length(selected))
    IO.puts(List.first(selected, "empty"))

    pairs = for left <- [1, 2], right <- [3, 4], do: {left, right}
    IO.puts(pairs === [{1, 3}, {1, 4}, {2, 3}, {2, 4}])

    empty = for _ <- [], do: IO.puts("unreachable")
    IO.puts(empty === [])

    range = for number <- 5..1//-2, number !== 3, do: number
    IO.puts(range === [5, 1])

    maximum = for number <- 9_223_372_036_854_775_807..9_223_372_036_854_775_807, do: number
    IO.puts(maximum === [9_223_372_036_854_775_807])
  end

  def wide_ranges do
    result = for number <- 9_223_372_036_854_775_807..9_223_372_036_854_775_809, do: number
    IO.puts(result === [9_223_372_036_854_775_807, 9_223_372_036_854_775_808, 9_223_372_036_854_775_809])
  end

  defp keep(value) do
    IO.puts(value)
    if value === 2, do: nil, else: :keep
  end
end
