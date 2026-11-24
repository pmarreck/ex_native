defmodule NativeListPatterns do
  def main do
    IO.puts(arguments(System.argv()))
    IO.puts(fields([{:ok, 7}, {:ok, 8}]))
    IO.puts(fields([{:ok, 9}]))
    IO.puts(ends([42]))

    tail = ["c", "d"]
    joined = [observed("a"), observed("b") | observed_tail(tail)]
    IO.puts(joined === ["a", "b", "c", "d"] and tail === ["c", "d"])
    IO.puts([7 | empty_tail()] === [7])

    previous = "old"
    updated = [previous = "new" | observed_tail([previous])]
    IO.puts(updated === ["new", "old"] and previous === "new")
  end

  defp arguments([]), do: "empty"
  defp arguments(["literal"]), do: "literal"
  defp arguments([same, same]), do: "repeated"

  defp arguments([head | tail]) do
    IO.puts(head)
    Enum.join(tail, "|")
  end

  defp fields([{:ok, _}, {:ok, number}]), do: number
  defp fields([{:ok, number} | rest]), do: elem(List.first(rest, {:ok, number}), 1)

  defp ends([only | []]), do: only
  defp ends(_), do: :unexpected

  defp observed(value) do
    IO.puts(value)
    value
  end

  defp observed_tail(value) do
    IO.puts("tail")
    value
  end

  defp empty_tail do
    IO.puts("empty tail")
    []
  end
end
