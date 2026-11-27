defmodule NativeMapSizes do
  # Maps of every size from empty to well past the sizes at which the native
  # representation changes, with atom, integer, binary and tuple keys mixed.
  def main do
    for size <- [0, 1, 2, 3, 4, 5, 15, 16, 17, 18, 33, 64] do
      forward = grow(%{}, 1, size)
      backward = grow_down(%{}, size)
      IO.puts(
        "#{size} #{map_size(forward)} #{forward == backward} #{sum(forward, size)} #{replaced(forward, size)}"
      )
    end

    IO.puts(update_checksum(%{}, 40, 0))
  end

  defp key(n) do
    case rem(n, 4) do
      0 -> n
      1 -> Integer.to_string(n)
      2 -> {n, n + 1}
      3 -> atom(n)
    end
  end

  defp atom(3), do: :three
  defp atom(7), do: :seven
  defp atom(n), do: n + 1000

  defp grow(map, n, size) when n > size, do: map
  defp grow(map, n, size), do: grow(Map.put(map, key(n), n * 10), n + 1, size)

  defp grow_down(map, 0), do: map
  defp grow_down(map, n), do: grow_down(Map.put(map, key(n), n * 10), n - 1)

  defp sum(map, size), do: sum(map, 1, size, 0)
  defp sum(_map, n, size, total) when n > size, do: total
  defp sum(map, n, size, total), do: sum(map, n + 1, size, total + Map.get(map, key(n), -1000000))

  # Replacing existing keys keeps the size and changes only the value.
  defp replaced(map, size) do
    updated = replace(map, 1, size)
    "#{map_size(updated)} #{updated == map} #{sum(updated, size)}"
  end

  defp replace(map, n, size) when n > size, do: map
  defp replace(map, n, size), do: replace(Map.put(map, key(n), n * 10 + 1), n + 1, size)

  defp update_checksum(_map, 0, total), do: total

  defp update_checksum(map, n, total) do
    map = Map.put(map, key(n), n)
    map = Map.put(map, key(n + 1), n + 1)
    update_checksum(map, n - 1, total + map_size(map) * 7 + Map.get(map, key(n), 0))
  end
end
