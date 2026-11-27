defmodule NativeDeepMaps do
  def main do
    tree = tree()
    a = update_in(tree.left.right.n, &(&1 + 10))
    b = put_in(tree.right.left.m, 99)
    c = Map.update!(tree, :left, fn side -> side end)
    IO.puts(a.left.right.n)
    IO.puts(a.left.left.n + a.right.right.m)
    IO.puts(b.right.left.m)
    IO.puts(b.right.left.n)
    IO.puts(c == tree)
    IO.puts(tree.left.left.n + a.left.right.n + b.right.left.m)
    IO.puts(Map.update!(%{count: 1, other: 2}, :count, &(&1 * 5)).count)
    IO.puts(Map.fetch!(tree.left, :right).m)
    IO.puts(Map.fetch!(%{one: 1, two: 2}, :two))
    IO.puts(fold(1000, tree, 0))
  end

  def missing_inner do
    IO.puts(put_in(tree().left.middle.n, 1).left.left.n)
  end

  def missing_update do
    IO.puts(Map.update!(tree().left.left, :top, & &1).n)
  end

  def missing_fetch do
    IO.puts(Map.fetch!(%{one: 1}, :two))
  end

  defp tree do
    %{
      left: %{left: %{n: 1, m: 2}, right: %{n: 3, m: 4}},
      right: %{left: %{n: 5, m: 6}, right: %{n: 7, m: 8}}
    }
  end

  defp fold(0, tree, sum), do: sum + tree.left.left.n + tree.right.right.m

  defp fold(n, tree, sum) do
    tree = update_in(tree.left.left.n, &rem(&1 * 3 + n, 1000))
    tree = put_in(tree.right.right.m, rem(n, 17))
    fold(n - 1, tree, sum + tree.left.left.n)
  end
end
