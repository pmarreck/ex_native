# Builds a map with Enum.reduce and Map.put, then deletes every key in
# insertion order. When each update reaches a uniquely owned map, the map is
# changed in place and the allocation count grows with the logarithm of the
# size; copying the map at each update would allocate at every step
# (tests/in-place/check.sh, docs/plan_context/runtime-optimization.md).
defmodule NativeInPlaceUpdates do
  def main do
    [count] = System.argv()
    n = String.to_integer(count)
    map = Enum.reduce(1..n, %{}, fn i, acc -> Map.put(acc, i, i * 2) end)
    IO.inspect({map_size(map), Map.get(map, n)})
    IO.inspect(map_size(delete_all(map, 1, n)))
  end

  defp delete_all(map, i, n) when i > n, do: map
  defp delete_all(map, i, n), do: delete_all(Map.delete(map, i), i + 1, n)
end
