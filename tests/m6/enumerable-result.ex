defmodule NativeObservedSource do
  defstruct [:mode, :word, :values]
end

defimpl Enumerable, for: NativeObservedSource do
  def reduce(%{mode: "plain", values: values}, state, callback) do
    Enumerable.List.reduce(values, state, callback)
  end

  def reduce(%{mode: "range", word: word}, state, callback) do
    result = Enumerable.Range.reduce(2..1//-1, state, callback)
    IO.puts(word)
    IO.puts(inspect(result))
    result
  end

  def reduce(%{word: word, values: values}, state, callback) do
    result = Enumerable.List.reduce(values, state, callback)
    IO.puts(word)
    IO.puts(inspect(result))
    result
  end

  def count(_), do: {:error, __MODULE__}
  def member?(_, _), do: {:error, __MODULE__}
  def slice(_), do: {:error, __MODULE__}
end

defmodule NativeEnumerableResult do
  def main do
    [mode, word] = System.argv()
    values = if mode == "empty", do: [], else: [1, 2]
    source = source(mode, word, values)

    try do
      result = Enum.reduce(source, initial(), fn item, accumulator ->
        if mode == "fail" do
          raise "reducer rejected an item"
        else
          IO.puts(item)
          case accumulator do
            :seed -> item
            number when is_integer(number) -> {:pair, number, item}
            other -> other
          end
        end
      end)
      IO.puts(inspect(result))
    rescue
      error in RuntimeError -> IO.puts(Exception.message(error))
    end
  end

  def comprehension do
    [mode, word] = System.argv()
    values = if mode == "empty", do: [], else: [1, 2]
    source = source(mode, word, values)

    result =
      for item <- source, item != 2, reduce: initial() do
        :seed -> {:picked, item}
        accumulator -> accumulator
      end

    IO.puts(inspect(result))
  end

  def unsupported do
    Enum.map(%NativeObservedSource{mode: "list", word: "visible", values: [1]}, & &1)
  end

  defp source(mode, word, values) do
    IO.puts("source")
    %NativeObservedSource{mode: mode, word: word, values: values}
  end

  defp initial do
    IO.puts("initial")
    :seed
  end
end
