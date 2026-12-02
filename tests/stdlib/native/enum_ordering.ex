defmodule EnumOrderingContract do
  def main do
    show_map(Enum.frequencies([1, 2, 1, 3, 2, 1]))
    show_map(Enum.frequencies_by(Stream.map([1, 2, 3, 4, 5], &logged/1), &rem(&1, 3)))
    show_map(Enum.group_by(Range.new(1, 5), &rem(&1, 3)))
    show_map(Enum.group_by([1, 2, 3, 4, 5], &rem(&1, 2), &logged/1))
    input = Stream.map([1, 2, 3], fn item -> IO.inspect({:read, item}); item end)
    show_map(Enum.group_by(input,
      fn item -> IO.inspect({:key, item}); rem(item, 2) end,
      fn item -> IO.inspect({:value, item}); item * 10 end))
    IO.inspect(Enum.uniq_by([1, 2, 3, 4, 5], &rem(logged(&1), 3)))
    IO.inspect(Enum.uniq_by([1, 1.0, 1, 1.0], fn value -> value end))
    IO.inspect(Enum.sort([5, 3, 4, 1], :asc))
    IO.inspect(Enum.sort(Range.new(2, 5), :desc))
    IO.inspect(Enum.sort([4, 1, 5, 2, 3], fn a, b -> rem(a, 3) <= rem(b, 3) end))
    pairs = [{1, :first}, {2, :second}, {1, :third}, {0, :fourth}, {2, :fifth}]
    IO.inspect(Enum.sort_by(pairs, &elem(&1, 0)))
    IO.inspect(Enum.sort_by(pairs, &elem(&1, 0), :desc))
    IO.inspect(Enum.sort_by(pairs, fn {key, label} -> IO.inspect({:key, label}); key end, fn a, b -> a > b end))
    IO.inspect(Enum.sort_by([], &logged/1))
  end

  defp show_map(map), do: IO.inspect(:lists.sort(Map.to_list(map)))

  defp logged(item) do
    IO.inspect({:mapped, item})
    item
  end
end
