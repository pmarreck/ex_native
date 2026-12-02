defmodule MapSetEnumerableContract do
  def main do
    verify(MapSet.new(), 0, false, [])
    verify(MapSet.new([5, 2, 1, 2]), 3, true, [1, 2, 5])
    verify(MapSet.new(Range.new(1, 5, 2)), 3, true, [1, 3, 5])
    verify(MapSet.new(MapSet.new([2, 4])), 2, false, [2, 4])
    verify(MapSet.new(Stream.map([5, 7, 3, 7], fn item ->
      IO.inspect({:received, item})
      item - 2
    end)), 3, true, [1, 3, 5])
  end

  defp verify(set, expected_size, expected_member, expected_items) do
    {:ok, ^expected_size} = Enumerable.count(set)
    {:ok, ^expected_member} = Enumerable.member?(set, 1)
    {:ok, false} = Enumerable.member?(set, 1.0)
    {:ok, ^expected_size, materialize} = Enumerable.slice(set)
    IO.inspect({:slice_fun, materialize == &MapSet.to_list/1})
    ^expected_items = Enum.sort(materialize.(set))
    {:suspended, [], resume} = Enumerable.reduce(set, {:suspend, []}, &collect/2)
    {:done, items} = resume.({:cont, []})
    ^expected_items = Enum.sort(items)
    {:halted, :stopped} = Enumerable.reduce(set, {:halt, :stopped}, fn _item, _acc -> :erlang.error(RuntimeError.exception("reducer called after halt")) end)
    IO.inspect({expected_size, expected_member, expected_items})
  end

  defp collect(item, reversed), do: {:cont, [item | reversed]}
end
