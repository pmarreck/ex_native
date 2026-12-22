defmodule ExNative.Std.Erlang.GbTrees do
  @moduledoc false

  def from_orddict(pairs) do
    size = length(pairs)
    {root, []} = subtree(pairs, size)
    {size, root}
  end

  # Consume sorted pairs once, in order. An even-sized tree uses
  # the higher of the two middle keys as its root.
  defp subtree(pairs, 0), do: {nil, pairs}
  defp subtree(pairs, count) do
    before = div(count, 2)
    {left, [{key, value} | rest]} = subtree(pairs, before)
    {right, tail} = subtree(rest, count - before - 1)
    {{key, value, left, right}, tail}
  end

  def lookup(key, {_size, root}), do: find(key, root)

  defp find(_key, nil), do: :none

  defp find(key, {pivot, value, left, right}) do
    cond do
      key < pivot -> find(key, left)
      key > pivot -> find(key, right)
      true -> {:value, value}
    end
  end

  def to_list({_size, root}), do: entries(root, [])

  # Visit the right subtree first so prepending produces ascending order.
  defp entries(nil, tail), do: tail

  defp entries({key, value, left, right}, tail) do
    entries(left, [{key, value} | entries(right, tail)])
  end
end
