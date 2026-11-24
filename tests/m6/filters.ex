defmodule NativeFilterBindings do
  def main do
    selected = for tag <- [:skip, :word, :skip, :word], word = choose(tag), do: word
    IO.puts(selected === ["word", "word"])

    values = for value <- [1, 2, 3], {:ok, number} = wrapped(value), number > 1, do: number
    IO.puts(values === [2, 3])
  end

  def mismatch do
    IO.puts("before")
    for value <- [:bad], {:ok, item} = value, do: item
  end

  defp choose(:skip), do: nil
  defp choose(:word), do: "word"
  defp wrapped(value), do: {:ok, value}
end
