defmodule NativeFilterBindings do
  def main do
    selected = for tag <- [:skip, :word, :skip, :word], word = choose(tag), do: word
    IO.puts(selected === ["word", "word"])

    values = for value <- [1, 2, 3], {:ok, number} = wrapped(value), number > 1, do: number
    IO.puts(values === [2, 3])

    nested =
      for value <- [1, 2, 3],
          (shifted = traced(value)) > 1,
          not (even = rem(shifted, 2) == 0) do
        middle = elem(pair = {value, shifted}, 1)
        {middle, pair, even}
      end

    IO.puts(nested === [{3, {2, 3}, false}])

    total =
      for value <- [1, 2], (number = value + 1) > 1, reduce: 0 do
        acc -> elem(_result = {acc, acc + number}, 1)
      end

    IO.puts(total === 5)
  end

  def mismatch do
    IO.puts("before")
    for value <- [:bad], {:ok, item} = value, do: item
  end

  defp choose(:skip), do: nil
  defp choose(:word), do: "word"
  defp wrapped(value), do: {:ok, value}

  defp traced(value) do
    IO.puts(value)
    value + 1
  end
end
