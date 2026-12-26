defmodule NativeCaughtCalls do
  # Each call fails with a list of 100 items, and the error is never printed.
  def main do
    {caught, sum} = caught(2_000, Enum.to_list(1..100), 0, 0)
    IO.puts("#{caught} caught, #{sum}")
  end

  defp caught(0, _items, count, sum), do: {count, sum}

  defp caught(n, items, count, sum) do
    first =
      try do
        only_one(n + 1, items)
        0
      rescue
        FunctionClauseError -> hd(items)
      end

    caught(n - 1, items, count + first, sum + n * first)
  end

  defp only_one(1, items), do: items
end
