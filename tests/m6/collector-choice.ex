defmodule NativeCollectorChoice do
  defstruct [:mode]
end

defimpl Collectable, for: NativeCollectorChoice do
  def into(%{mode: "add"}) do
    IO.puts("add setup")
    {10, fn
      count, {:cont, item} -> count + item
      count, :done -> {:added, count}
      initial, :halt -> IO.puts("add halt #{initial}")
    end}
  end

  def into(_) do
    IO.puts("subtract setup")
    {20, fn
      count, {:cont, item} -> count - item
      count, :done -> {:subtracted, count}
      initial, :halt -> IO.puts("subtract halt #{initial}")
    end}
  end
end

defmodule NativeCollectorChoiceEntry do
  def main do
    [mode, options] = System.argv()
    numbers = if options == "empty", do: [], else: [1, 2, 3]

    try do
      result =
        for item <- numbers, into: %NativeCollectorChoice{mode: mode} do
          IO.puts(item)
          if options == "fail" and item == 2, do: raise("collection failed")
          item
        end
      IO.inspect(result)
    rescue
      RuntimeError -> IO.puts("failed")
    end
  end
end
