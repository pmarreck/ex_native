defmodule NativeRuntimeSlice do
  defstruct [:items, :mode]
end

defimpl Enumerable, for: NativeRuntimeSlice do
  def slice(%NativeRuntimeSlice{items: items, mode: mode}) do
    IO.puts("slice")
    if mode == "slice-error", do: raise("slice failed")
    {:ok, length(items), callback(items, mode)}
  end

  defp callback(items, mode) do
    IO.puts("callback prepared")

    fn first, count, step ->
      IO.puts("callback #{first} #{count} #{step}")
      if mode == "callback-error", do: raise("callback failed")

      for index <- first..(first + (count - 1) * step)//step do
        {:ok, value} = Enum.fetch(items, index)
        value
      end
    end
  end

  def reduce(%NativeRuntimeSlice{items: items}, state, callback) do
    IO.puts("reduce")
    Enumerable.List.reduce(items, state, callback)
  end

  def count(_), do: {:error, __MODULE__}
  def member?(_, _), do: {:error, __MODULE__}
end

defmodule NativeEnumerableRuntimeSlice do
  def main do
    [amount, mode | items] = System.argv()

    try do
      result =
        case amount do
          "last" -> Enum.take(source(mode, items), -1)
          "two" -> Enum.take(source(mode, items), -2)
          "min" -> Enum.take(source(mode, items), -9_223_372_036_854_775_808)
          _ -> Enum.take(source(mode, items), -9)
        end

      IO.inspect(result)
    rescue
      error in RuntimeError -> IO.puts(error.message)
    end
  end

  defp source(mode, items) do
    IO.puts("argument")
    if mode == "argument-error", do: raise("argument failed")
    %NativeRuntimeSlice{items: items, mode: mode}
  end
end
