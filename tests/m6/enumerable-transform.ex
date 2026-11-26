defmodule NativeTransformSource do
  defstruct [:mode, :word, :values]
end

defimpl Enumerable, for: NativeTransformSource do
  def reduce(%{mode: "plain", values: values}, state, callback) do
    Enumerable.List.reduce(values, state, callback)
  end

  def reduce(%{mode: mode, word: word, values: values}, state, callback) do
    IO.puts("delegate")

    try do
      result =
        if mode == "range" do
          Enumerable.Range.reduce(2..1//-1, state, callback)
        else
          Enumerable.List.reduce(acquire(values, mode), state, callback)
        end

      IO.puts("finish")
      transform(result, mode, word)
    after
      IO.puts("cleanup")

      if mode == "double-error" or mode == "cleanup-error" do
        raise "cleanup failed"
      end
    end
  end

  defp acquire(values, mode) do
    IO.puts("acquire")
    if mode == "source-error", do: raise("source failed"), else: values
  end

  defp transform({:done, accumulator} = result, mode, word) do
    IO.puts(inspect(result))

    if mode == "finish-error" or mode == "double-error" do
      raise "finish failed"
    end

    tag = if mode == "halted-result", do: :halted, else: :done
    {tag, {:transformed, accumulator, word}}
  end

  def count(_), do: {:error, __MODULE__}
  def member?(_, _), do: {:error, __MODULE__}
  def slice(_), do: {:error, __MODULE__}
end

defmodule NativeEnumerableTransform do
  def main do
    [mode, word] = System.argv()

    try do
      result = Enum.reduce(source(mode, word), seed(), reducer(mode))
      IO.puts(inspect(result))
    rescue
      error in RuntimeError -> IO.puts(Exception.message(error))
    end
  end

  def unsupported do
    for value <- source("list", "x"), reduce: :seed do
      _ -> value
    end
  end

  defp source(mode, word) do
    IO.puts("source")
    values = if mode == "empty", do: [], else: [1, 2]
    %NativeTransformSource{mode: mode, word: word, values: values}
  end

  defp seed do
    IO.puts("seed")
    :seed
  end

  defp reducer(mode) do
    IO.puts("reducer")

    fn item, previous ->
      IO.puts(item)

      if mode == "callback-error" do
        raise "callback failed"
      end

      case previous do
        :seed -> item
        number when is_integer(number) -> {:pair, number, item}
        pair -> pair
      end
    end
  end
end
