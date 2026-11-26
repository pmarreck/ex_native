defmodule NativeOwnReduction do
  defstruct [:items]
end

defimpl Enumerable, for: NativeOwnReduction do
  def count(_), do: {:error, __MODULE__}
  def member?(_, _), do: {:error, __MODULE__}
  def slice(_), do: {:error, __MODULE__}

  def reduce(%NativeOwnReduction{items: items}, command, reducer) do
    IO.puts("protocol")
    walk(items, command, reducer)
  end

  defp walk(_items, {:halt, total}, _reducer), do: {:halted, total}

  defp walk(items, {:suspend, total}, reducer) do
    {:suspended, total, &walk(items, &1, reducer)}
  end

  defp walk([], {:cont, total}, _reducer), do: {:done, total}
  defp walk(["stop" | _rest], {:cont, total}, _reducer), do: {:done, total}

  defp walk([item | rest], {:cont, total}, reducer) do
    IO.puts(item)
    walk(rest, reducer.(item, total), reducer)
  end
end

defmodule NativeOwnReductionProbe do
  def main do
    [mode | items] = System.argv()

    try do
      IO.puts(Enum.reduce(source(items), seed(), callback(mode)))
    rescue
      error in RuntimeError -> IO.puts(error.message)
    end
  end

  def comprehension do
    [mode | items] = System.argv()
    prefix = prefix()

    try do
      result =
        for item <- source(items) do
          IO.puts("body:" <> item)
          if mode == "error" and item == "fail", do: raise("body failed")
          prefix <> item
        end

      IO.inspect(result)
    rescue
      error in RuntimeError -> IO.puts(error.message)
    end
  end

  def comprehension_builtins do
    items = for item <- System.argv(), do: item
    numbers = for item <- 1..2, do: item
    IO.inspect(items)
    IO.inspect(numbers)
  end

  defp prefix do
    IO.puts("prefix")
    "a:"
  end

  defp source(items) do
    IO.puts("source")
    %NativeOwnReduction{items: items}
  end

  defp seed do
    IO.puts("seed")
    0
  end

  defp callback(mode) do
    IO.puts("callback prepared")

    fn item, total ->
      IO.puts("callback")
      if mode == "error" and item == "fail", do: raise("reducer failed")
      byte_size(item) + total
    end
  end
end
