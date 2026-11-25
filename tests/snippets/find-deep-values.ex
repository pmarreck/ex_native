defmodule EnumTools do

  def find_deep_values(map, value) when is_map(map), do: find_deep_values(map, value, [])

  defp find_deep_values(map, value, path) do
    Enum.flat_map(map, fn
      {key, child} when is_map(child) -> find_deep_values(child, value, [key | path])
      {key, leaf} when leaf == value -> [Enum.reverse([key | path])]
      _ -> []
    end)
  end
end



defmodule NativeDeepValues do
  def main do
    needle = List.first(System.argv(), "found")
    paths = EnumTools.find_deep_values(%{branch: %{one: %{two: "found"}}, other: "unused"}, needle)
    IO.puts(paths === [[:branch, :one, :two]])
    IO.puts(paths === [[:other]])
    IO.puts(paths === [])
  end

  def effects do
    list = Enum.flat_map(["empty", "nested", "values"], fn item ->
      IO.puts(item)
      case item do
        "empty" -> []
        "nested" -> [[1, 2]]
        _ -> [3, 4]
      end
    end)
    IO.puts(list === [[1, 2], 3, 4])
    IO.puts(Enum.flat_map([1, 3], fn last -> 1..last end) === [1, 1, 2, 3])
  end
end
