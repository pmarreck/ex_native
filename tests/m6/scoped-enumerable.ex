defmodule NativeScopedEnumerable do
  defstruct [:word]
end

defimpl Enumerable, for: NativeScopedEnumerable do
  def count(_), do: {:error, __MODULE__}
  def member?(_, _), do: {:error, __MODULE__}
  def slice(_), do: {:error, __MODULE__}

  def reduce(%{word: "bare"}, state, callback), do: Enumerable.List.reduce(["bare"], state, callback)

  def reduce(%{word: word}, state, callback) do
    try do
      middle(word, state, callback)
    after
      IO.puts("outer cleanup")
      if word == "cleanup failure", do: raise("outer failed")
    end
  end

  defp middle(word, state, callback) do
    try do
      inner(word, state, callback)
    after
      IO.puts("middle cleanup")
      if word == "cleanup failure", do: raise("middle failed")
    end
  end

  defp inner(word, state, callback) do
    IO.puts("inner setup")
    if word == "setup failure", do: raise("setup failed")

    try do
      IO.puts("source")
      source = if word == "source failure", do: raise("source failed"), else: ["first", word]
      Enumerable.List.reduce(source, state, callback)
    after
      IO.puts("inner cleanup")
      if word == "cleanup failure", do: raise("inner failed")
    end
  end
end

defmodule NativeScopedResult do
  defstruct [:values]
end

defimpl Enumerable, for: NativeScopedResult do
  def count(_), do: {:error, __MODULE__}
  def member?(_, _), do: {:error, __MODULE__}
  def slice(_), do: {:error, __MODULE__}

  def reduce(%{values: values}, state, callback) do
    try do
      report(values, state, callback)
    after
      IO.puts("result cleanup")
    end
  end

  defp report(values, state, callback) do
    result = Enumerable.List.reduce(values, state, callback)
    IO.inspect(result)
    result
  end
end

defmodule NativeScopedResultEntry do
  def main do
    source = %NativeScopedResult{values: ["a", "b"]}
    IO.inspect(Enum.reduce(source, "", fn value, _ -> value end))
    IO.inspect(for value <- source, reduce: "" do
      previous -> previous <> value
    end)
  end

  def unsupported do
    IO.inspect(Enum.map(%NativeScopedResult{values: ["a"]}, fn value -> value end))
  end
end

defmodule NativeScopedEnumerableEntry do
  def main do
    [word] = System.argv()
    source = %NativeScopedEnumerable{word: word}

    try do
      IO.inspect(for item <- source, do: transform(item, word))
    rescue
      error in RuntimeError -> IO.puts(error.message)
    end

    try do
      IO.inspect(Enum.map(source, fn item -> transform(item, word) end))
    rescue
      error in RuntimeError -> IO.puts(error.message)
    end

    try do
      IO.inspect(Enum.reduce(source, "", fn item, _ -> transform(item, word) end))
    rescue
      error in RuntimeError -> IO.puts(error.message)
    end
  end

  defp transform(item, word) do
    IO.puts(item)
    if word == "callback failure", do: raise("callback failed"), else: item
  end
end
