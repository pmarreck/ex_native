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

    discard_empty([])

    range = for number <- 5..1//-2, number !== 3, do: number
    IO.puts(range === [5, 1])

    maximum = for number <- 9_223_372_036_854_775_807..9_223_372_036_854_775_807, do: number
    IO.puts(maximum === [9_223_372_036_854_775_807])
  end

  def wide_ranges do
    result = for number <- 9_223_372_036_854_775_807..9_223_372_036_854_775_809, do: number
    IO.puts(result === [9_223_372_036_854_775_807, 9_223_372_036_854_775_808, 9_223_372_036_854_775_809])

    minimum = -9_223_372_036_854_775_808
    maximum = 9_223_372_036_854_775_807
    IO.puts((for number <- (maximum - 1)..maximum, do: number) === [maximum - 1, maximum])
    descending = %Range{first: minimum + 1, last: minimum, step: -1}
    underflow = %Range{first: maximum, last: minimum, step: minimum}
    wide_step = %Range{first: 0, last: 3, step: maximum + 1}
    IO.puts((for number <- descending, do: number) === [minimum + 1, minimum])
    IO.puts((for number <- underflow, do: number) === [maximum, -1])
    IO.puts((for number <- wide_step, do: number) === [0])
  end

  def maps do
    entries = map_entries()

    filtered = for {key, value} when value > 0 <- entries, into: %{}, do: {key, value}
    IO.puts(filtered === %{1 => 10, 1.0 => 20})

    total = for {_key, value} <- entries, reduce: 0 do
      accumulator -> accumulator + value
    end
    IO.puts(total)

    found = for {:status, :ready} <- %{status: :ready}, reduce: false do
      _accumulator -> true
    end
    IO.puts(found)

    empty = for _ <- %{}, do: IO.puts("unreachable")
    IO.puts(empty === [])

    loose_tag = for item <- %{__struct__: "data"}, into: %{}, do: item
    IO.puts(loose_tag === %{__struct__: "data"})
  end

  def tagged_map do
    for item <- %{__struct__: :missing_enumerable, value: :entry}, do: IO.puts(item)
  end

  defp discard_empty(values) do
    for value <- values, do: IO.inspect(value)
    IO.puts("done")
  end

  defp map_entries do
    IO.puts("map input")
    %{1 => 10, 1.0 => 20, :skip => 0}
  end

  defp keep(value) do
    IO.puts(value)
    if value === 2, do: nil, else: :keep
  end
end
