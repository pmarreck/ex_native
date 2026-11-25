defmodule NativeMixedCleanup do
  defstruct [:mode, :item]
end

defimpl Enumerable, for: NativeMixedCleanup do
  def count(_), do: {:error, __MODULE__}
  def member?(_, _), do: {:error, __MODULE__}
  def slice(_), do: {:error, __MODULE__}

  def reduce(%{mode: "always", item: item}, state, callback) do
    try do
      IO.puts("range input")
      source = if item == "input failure", do: raise("input failed"), else: 3..1//-1
      Enumerable.Range.reduce(source, state, callback)
    after
      IO.puts("always completion")
    end
  end

  def reduce(%{mode: "success", item: item}, state, callback) do
    IO.puts("list input")
    source = if item == "input failure", do: raise("input failed"), else: [item, "last"]
    result = Enumerable.List.reduce(source, state, callback)
    IO.puts("success completion")
    result
  end

  def reduce(_, state, callback) do
    IO.puts("empty input")
    Enumerable.List.reduce([], state, callback)
  end
end

defmodule NativeMixedCleanupEntry do
  def main do
    [mode, item] = System.argv()
    sequence = %NativeMixedCleanup{mode: mode, item: item}

    try do
      IO.inspect(for entry <- sequence, do: transform(entry, item))
    rescue
      RuntimeError -> IO.puts("failed")
    end

    try do
      IO.inspect(Enum.map(sequence, fn entry -> transform(entry, item) end))
    rescue
      RuntimeError -> IO.puts("failed")
    end

    try do
      IO.inspect(Enum.reduce(sequence, 0, fn entry, count ->
        transform(entry, item)
        count + 1
      end))
    rescue
      RuntimeError -> IO.puts("failed")
    end
  end

  defp transform(entry, "callback failure") do
    IO.puts(entry)
    raise("callback failed")
  end

  defp transform(entry, _) do
    IO.puts(entry)
    entry
  end
end
