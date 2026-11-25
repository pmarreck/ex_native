defmodule NativeMixedSequence do
  defstruct [:mode, :word]
end

defimpl Enumerable, for: NativeMixedSequence do
  def count(_), do: {:error, __MODULE__}
  def member?(_, _), do: {:error, __MODULE__}
  def slice(_), do: {:error, __MODULE__}

  def reduce(sequence, state, callback) do
    try do
      case sequence.mode do
        "range" ->
          IO.puts("range source")
          Enumerable.Range.reduce(9..5//-2, state, callback)
        "empty" ->
          IO.puts("empty list")
          Enumerable.List.reduce([], state, callback)
        _ ->
          IO.puts("list source")
          Enumerable.List.reduce([sequence.word, "last"], state, callback)
      end
    after
      IO.puts("cleanup")
    end
  end
end

defmodule NativeMixedEnumerable do
  def main do
    [mode, word] = System.argv()
    sequence = %NativeMixedSequence{mode: mode, word: word}
    IO.inspect(for item <- sequence, do: mark(item))
    IO.inspect(Enum.map(sequence, &mark/1))

    count =
      try do
        Enum.reduce(sequence, 0, fn item, count ->
          if word == "fail", do: raise("reducer broke")
          mark(item)
          count + 1
        end)
      rescue
        RuntimeError -> :failed
      end
    IO.inspect(count)
  end

  defp mark(item) do
    IO.puts("item")
    item
  end
end
