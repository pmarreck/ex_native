defmodule NativeListSequence do
  defp traced(label, value) do
    IO.puts(label)
    value
  end

  def main do
    args = System.argv()
    items = [:north, 42, "east"]
    index = String.to_integer(List.first(args, "0"))

    IO.puts(Enum.reverse(items) === ["east", 42, :north])
    IO.puts(Enum.reverse(Enum.reverse(args)) === args)
    IO.puts(Enum.reverse([]) === [])
    IO.puts(Enum.take(items, 2) === [:north, 42])
    IO.puts(Enum.take(items, 0) === [])
    IO.puts(Enum.take(items, -2) === [42, "east"])
    IO.puts(Enum.take(items, 8) === items)
    IO.puts(Enum.take(items, -8) === items)
    IO.puts(Enum.take([], -1) === [])
    IO.puts(Enum.take(traced("list", args), traced("index", -1)) === Enum.reverse(Enum.take(Enum.reverse(args), 1)))
    IO.puts(Enum.fetch(items, 1) === {:ok, 42})
    IO.puts(Enum.fetch(items, -1) === {:ok, "east"})
    IO.puts(Enum.fetch(items, -3) === {:ok, :north})
    IO.puts(Enum.fetch(items, -4) === :error)
    IO.puts(Enum.fetch(items, 3) === :error)
    IO.puts(Enum.fetch([], 0) === :error)
    IO.puts(Enum.min([42, :first, "east", -2]) === -2)
    IO.puts(Enum.min([2.0, 2, 3]) === 2.0)
    IO.puts(Enum.min([2, 2.0, 3]) === 2)
    IO.puts(Enum.min(["east", "west", "north"]) === "east")

    selected = if args === [], do: [5, 1, 2], else: [2, "east"]
    IO.puts(Enum.min(selected) === if(args === [], do: 1, else: 2))
    IO.puts(Enum.take(items, index) === if(index === 0, do: [], else: items))
    IO.puts(List.duplicate(traced("element", {:ok, "east"}), traced("count", 2)) === [{:ok, "east"}, {:ok, "east"}])
    IO.puts(List.duplicate(items, 0) === [])

    try do
      List.duplicate(:item, -1)
    rescue
      _ in FunctionClauseError -> IO.puts("negative count")
    end

    case Enum.fetch(items, index) do
      {:ok, value} -> IO.puts(value)
      :error -> IO.puts("outside list")
    end

    try do
      Enum.min([])
    rescue
      _ in Enum.EmptyError -> IO.puts("empty enumeration")
    end
  end
end
