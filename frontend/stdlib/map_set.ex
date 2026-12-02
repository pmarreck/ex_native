defmodule ExNative.Std.MapSet do
  @moduledoc false

  def new, do: set(%{})
  def new(%MapSet{} = set), do: set
  def new(enumerable), do: new(enumerable, &identity/1)

  def new(enumerable, transform) when is_function(transform, 1) do
    result = Enumerable.reduce(enumerable, {:cont, []}, fn element, entries ->
      {:cont, [{transform.(element), []} | entries]}
    end)

    case result do
      {:done, entries} -> set(Map.new(entries))
      {:halted, entries} -> set(Map.new(entries))
    end
  end

  def put(%MapSet{map: map}, element), do: set(Map.put(map, element, []))
  def delete(%MapSet{map: map}, element), do: set(Map.delete(map, element))
  def member?(%MapSet{map: map}, element), do: Map.has_key?(map, element)
  def size(%MapSet{map: map}), do: map_size(map)
  def equal?(%MapSet{map: left}, %MapSet{map: right}), do: left === right
  def to_list(%MapSet{map: map}), do: Map.keys(map)

  def union(%MapSet{map: left}, %MapSet{map: right}), do: set(Map.merge(left, right))

  def difference(%MapSet{map: left}, %MapSet{map: right}),
    do: set(remove_members(Map.keys(right), left))

  def intersection(%MapSet{map: left}, %MapSet{map: right}),
    do: set(keep_members(Map.keys(left), left, right))

  def symmetric_difference(%MapSet{} = left, %MapSet{} = right),
    do: union(difference(left, right), difference(right, left))

  def subset?(%MapSet{map: left}, %MapSet{map: right}),
    do: all_members?(Map.keys(left), right)

  def disjoint?(%MapSet{map: left}, %MapSet{map: right}) when map_size(left) <= map_size(right),
    do: no_members?(Map.keys(left), right)
  def disjoint?(%MapSet{map: left}, %MapSet{map: right}),
    do: no_members?(Map.keys(right), left)

  def filter(%MapSet{} = values, fun) when is_function(fun) do
    {kept, _} = split_with(values, fun)
    kept
  end

  def reject(%MapSet{} = values, fun) when is_function(fun) do
    {_, rejected} = split_with(values, fun)
    rejected
  end

  def split_with(%MapSet{map: map}, fun) when is_function(fun) do
    {kept, rejected} = divide(Map.keys(map), fun, map, map)
    {set(kept), set(rejected)}
  end

  defp set(map), do: %MapSet{map: map}
  defp identity(value), do: value

  defp remove_members([], left), do: left
  defp remove_members([value | rest], left),
    do: remove_members(rest, Map.delete(left, value))

  defp keep_members([], left, _right), do: left
  defp keep_members([value | rest], left, right) do
    case Map.has_key?(right, value) do
      true -> keep_members(rest, left, right)
      false -> keep_members(rest, Map.delete(left, value), right)
    end
  end

  defp all_members?([], _), do: true
  defp all_members?([value | rest], map) do
    case Map.has_key?(map, value) do
      true -> all_members?(rest, map)
      false -> false
    end
  end

  defp no_members?([], _), do: true
  defp no_members?([value | rest], map) do
    case Map.has_key?(map, value) do
      true -> false
      false -> no_members?(rest, map)
    end
  end

  defp divide([], _fun, kept, rejected), do: {kept, rejected}
  defp divide([value | rest], fun, kept, rejected) do
    case fun.(value) do
      nil -> divide(rest, fun, Map.delete(kept, value), rejected)
      false -> divide(rest, fun, Map.delete(kept, value), rejected)
      _ -> divide(rest, fun, kept, Map.delete(rejected, value))
    end
  end
end
