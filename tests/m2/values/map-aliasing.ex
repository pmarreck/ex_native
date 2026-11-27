defmodule NativeMapAliasing do
  # Updates must not show through other references to the same map, however the
  # update is reached: directly, through a loop parameter, or through a chain
  # of nested updates.
  def main do
    base = %{a: 1, b: 2, c: 3}
    changed = Map.put(base, :a, 100)
    IO.puts("#{base.a} #{changed.a} #{base.b} #{changed.b}")

    snapshot = fill(%{}, 5, 0)
    grown = fill(snapshot, 10, 100)
    IO.puts("#{map_size(snapshot)} #{map_size(grown)} #{sum(snapshot)} #{sum(grown)}")

    again = fill(snapshot, 7, 1000)
    IO.puts("#{map_size(snapshot)} #{map_size(again)} #{sum(snapshot)} #{sum(again)}")

    tree = %{left: %{mid: %{n: 1, m: 2}, other: %{n: 3, m: 4}}, right: %{mid: %{n: 5, m: 6}, other: %{n: 7, m: 8}}}
    a = update_in(tree.left.mid.n, &(&1 + 10))
    b = put_in(tree.right.other.m, 99)
    c = update_in(a.left.mid.m, &(&1 * 2))
    IO.puts("#{tree.left.mid.n} #{a.left.mid.n} #{b.left.mid.n} #{c.left.mid.n}")
    IO.puts("#{tree.right.other.m} #{a.right.other.m} #{b.right.other.m} #{c.right.other.m}")
    IO.puts("#{tree.left.mid.m} #{a.left.mid.m} #{c.left.mid.m}")

    {first, second} = pair(base)
    IO.puts("#{first.a} #{second.a} #{base.a}")
    IO.puts(shared_loop(base, 5, 0))
    IO.puts("#{base.a} #{base.b}")
  end

  defp fill(map, 0, _bias), do: map
  defp fill(map, n, bias), do: fill(Map.put(map, n, n + bias), n - 1, bias)

  defp sum(map), do: sum(map, 10, 0)
  defp sum(_map, 0, total), do: total
  defp sum(map, n, total), do: sum(map, n - 1, total + Map.get(map, n, 0))

  defp pair(map), do: {Map.put(map, :a, 7), Map.put(map, :a, 8)}

  defp shared_loop(_map, 0, total), do: total

  defp shared_loop(map, n, total) do
    other = Map.put(map, :a, n)
    shared_loop(map, n - 1, total + other.a + map.a)
  end
end
