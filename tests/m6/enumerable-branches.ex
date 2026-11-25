defmodule NativeAlwaysBranches do
  defstruct [:mode, :word]
end

defimpl Enumerable, for: NativeAlwaysBranches do
  def count(_), do: {:error, __MODULE__}
  def member?(_, _), do: {:error, __MODULE__}
  def slice(_), do: {:error, __MODULE__}

  def reduce(%{mode: "range", word: word}, state, callback) do
    try do
      IO.puts("range input")
      Enumerable.Range.reduce(7..3//-2, state, callback)
    after
      IO.puts("range cleanup " <> word)
    end
  end

  def reduce(%{mode: "empty"}, state, callback) do
    try do
      IO.puts("empty input")
      Enumerable.List.reduce([], state, callback)
    after
      IO.puts("empty cleanup")
    end
  end

  def reduce(sequence, state, callback) do
    IO.puts("list input")
    Enumerable.List.reduce([sequence.word, "end"], state, callback)
  end
end

defmodule NativeSuccessBranches do
  defstruct [:mode, :word]
end

defimpl Enumerable, for: NativeSuccessBranches do
  def count(_), do: {:error, __MODULE__}
  def member?(_, _), do: {:error, __MODULE__}
  def slice(_), do: {:error, __MODULE__}

  def reduce(sequence, state, callback) do
    case sequence.mode do
      "range" ->
        IO.puts("range input")
        result = Enumerable.Range.reduce(7..3//-2, state, callback)
        IO.puts("range completion " <> sequence.word)
        result

      "empty" ->
        IO.puts("empty input")
        Enumerable.List.reduce([], state, callback)

      _ ->
        IO.puts("list input")
        Enumerable.List.reduce([sequence.word, "end"], state, callback)
    end
  end
end

defmodule NativeEnumerableBranches do
  def main do
    [policy, mode, word] = System.argv()

    case policy do
      "always" -> demonstrate(%NativeAlwaysBranches{mode: mode, word: word}, word)
      "success" -> demonstrate(%NativeSuccessBranches{mode: mode, word: word}, word)
    end
  end

  defp demonstrate(sequence, word) do
    IO.inspect(for item <- sequence, do: mark(item))
    IO.inspect(Enum.map(sequence, &mark/1))

    count =
      try do
        Enum.reduce(sequence, 0, fn item, count ->
          if word == "fail", do: raise("callback failed")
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
