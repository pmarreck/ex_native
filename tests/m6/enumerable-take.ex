defmodule NativeTakeSource do
  defstruct [:mode, :values]
end

defimpl Enumerable, for: NativeTakeSource do
  def reduce(%NativeTakeSource{mode: mode, values: values}, state, callback) do
    IO.puts("setup")
    if mode == "setup-error", do: raise("setup failed")

    try do
      result =
        case mode do
          "range" -> Enumerable.Range.reduce(3..1//-1, state, callback)
          "wide-range" -> Enumerable.Range.reduce(1..1_000_000_000, state, callback)
          _ -> Enumerable.List.reduce(acquire(values, mode), state, callback)
        end

      observe(result, mode)
      result
    after
      IO.puts("cleanup")

      if mode == "cleanup-error" or mode == "double-error" do
        raise "cleanup failed"
      end
    end
  end

  defp acquire(values, mode) do
    IO.puts("acquire")
    if mode == "source-error", do: raise("source failed"), else: values
  end

  defp observe(result, mode) do
    IO.puts("complete")
    IO.puts(inspect(result))

    if mode == "finish-error" or mode == "double-error" do
      raise "finish failed"
    end
  end

  def count(_), do: {:error, __MODULE__}
  def member?(_, _), do: {:error, __MODULE__}

  def slice(_) do
    IO.puts("slice")
    {:error, __MODULE__}
  end
end

defmodule NativeEnumerableTake do
  def main do
    [amount, mode] = System.argv()

    try do
      result =
        case amount do
          "zero" -> Enum.take(source(mode), 0)
          "one" -> Enum.take(source(mode), 1)
          "two" -> Enum.take(source(mode), 2)
          "wide" -> Enum.take(source(mode), 9_223_372_036_854_775_807)
          _ -> Enum.take(source(mode), 4)
        end

      IO.puts(inspect(result))
    rescue
      error in RuntimeError -> IO.puts(error.message)
    end
  end

  def negative do
    IO.puts(inspect(Enum.take(source("list"), -1)))
  end

  defp source(mode) do
    IO.puts("argument")
    if mode == "argument-error", do: raise("argument failed")

    values = if mode == "empty", do: [], else: ["a", "b"]
    %NativeTakeSource{mode: mode, values: values}
  end
end
