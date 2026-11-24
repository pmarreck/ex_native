defmodule NativeListPatterns do
  def main do
    IO.puts(arguments(System.argv()))
    IO.puts(fields([{:ok, 7}, {:ok, 8}]))
    IO.puts(fields([{:ok, 9}]))
    IO.puts(ends([42]))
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
end
