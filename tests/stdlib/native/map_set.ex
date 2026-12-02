defmodule NativeMapSetContract do
  def main do
    empty = MapSet.new()
    print(empty)
    left = MapSet.new([1, 2, 3, 3, 4])
    right = MapSet.new(Range.new(3, 9, 2))
    transformed = MapSet.new([1, 2, 3, 4, 5, 6], fn value -> rem(value, 3) end)
    print(left)
    print(right)
    print(transformed)
    print(MapSet.put(left, 5))
    print(MapSet.delete(left, 2))
    print(MapSet.delete(left, 99))
    print(MapSet.union(left, right))
    print(MapSet.intersection(left, right))
    print(MapSet.difference(left, right))
    print(MapSet.symmetric_difference(left, right))
    print(MapSet.filter(left, fn value -> rem(value, 2) == 0 end))
    print(MapSet.reject(left, fn value -> value < 3 end))
    {lower, upper} = MapSet.split_with(left, fn value -> value < 3 end)
    print(lower)
    print(upper)

    IO.inspect({MapSet.member?(left, 2), MapSet.member?(left, 9), MapSet.member?(left, 1.0)})
    IO.inspect({MapSet.equal?(MapSet.new([1, 2, 3, 4]), left), MapSet.equal?(left, right)})
    IO.inspect({MapSet.subset?(lower, left), MapSet.subset?(right, left), MapSet.subset?(empty, left)})
    IO.inspect({MapSet.disjoint?(left, right), MapSet.disjoint?(lower, right), MapSet.disjoint?(right, empty)})

    mixed = MapSet.new([1, 1.0, :one, {1, :one}, <<1>>, :one])
    IO.inspect({MapSet.size(mixed), MapSet.member?(mixed, 1), MapSet.member?(mixed, 1.0),
      MapSet.member?(mixed, {1, :one}), MapSet.member?(mixed, {1.0, :one})})
    print(Enum.into([4, 3, 2, 1, 7], empty))
    IO.inspect({Enum.count(left), Enum.member?(left, 3), Enum.reduce(left, 0, fn item, sum -> item + sum end)})
    :ok
  end

  defp print(set), do: IO.inspect({MapSet.size(set), Enum.sort(MapSet.to_list(set))})
end
