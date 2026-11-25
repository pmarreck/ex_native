defmodule NativeNestedCleanup do
  defstruct [:word]
end

defimpl Enumerable, for: NativeNestedCleanup do
  def count(_), do: {:error, __MODULE__}
  def member?(_, _), do: {:error, __MODULE__}
  def slice(_), do: {:error, __MODULE__}

  def reduce(%{word: word}, state, callback) do
    try do
      try do
        IO.puts("source")
        source = if word == "source failure", do: raise("source failed"), else: ["first", word]
        Enumerable.List.reduce(source, state, callback)
      after
        IO.puts("inner cleanup")
        if word == "both fail", do: raise("inner failed")
      end
    after
      IO.puts("outer cleanup")
      if word == "both fail", do: raise("outer failed")
    end
  end
end

defmodule NativeNestedCleanupEntry do
  def main do
    [word] = System.argv()
    source = %NativeNestedCleanup{word: word}

    try do
      IO.inspect(for value <- source, do: transform(value, word))
    rescue
      error in RuntimeError -> IO.puts(error.message)
    end

    try do
      IO.inspect(Enum.map(source, fn value -> transform(value, word) end))
    rescue
      error in RuntimeError -> IO.puts(error.message)
    end
  end

  defp transform(value, word) do
    IO.puts(value)
    if word == "callback failure", do: raise("callback failed"), else: value
  end
end
