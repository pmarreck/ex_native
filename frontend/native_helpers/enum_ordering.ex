defmodule ExNative.Native.EnumOrdering do
  @moduledoc false
  alias ExNative.Native.EnumConsumers

  def frequencies(enumerable), do: frequencies_by(enumerable, fn item -> item end)

  def frequencies_by(enumerable, key) when is_function(key, 1) do
    EnumConsumers.reduce_while(enumerable, %{}, fn item, counts ->
      {:cont, Map.update(counts, key.(item), 1, fn count -> count + 1 end)}
    end)
  end

  def group_by(enumerable, key), do: group_by(enumerable, key, fn item -> item end)

  def group_by(enumerable, key, mapped_value)
      when :erlang.andalso(is_function(key, 1), is_function(mapped_value, 1)) do
    reversed = reverse_items(enumerable)
    EnumConsumers.reduce_while(reversed, %{}, fn item, groups ->
      group = key.(item)
      value = mapped_value.(item)
      {:cont, Map.update(groups, group, [value], fn values -> [value | values] end)}
    end)
  end

  def uniq_by(enumerable, key) when is_function(key, 1) do
    {_seen, reversed} = EnumConsumers.reduce_while(enumerable, {%{}, []}, fn item, {seen, output} ->
      value = key.(item)
      case Map.has_key?(seen, value) do
        true -> {:cont, {seen, output}}
        false -> {:cont, {Map.put(seen, value, true), [item | output]}}
      end
    end)

    :lists.reverse(reversed)
  end

  def sort(enumerable), do: sort(enumerable, :asc)
  def sort(enumerable, :asc), do: :lists.sort(to_list(enumerable))
  def sort(enumerable, :desc), do: :lists.sort(fn a, b -> a >= b end, to_list(enumerable))
  def sort(enumerable, comparator) when is_function(comparator, 2),
    do: :lists.sort(comparator, to_list(enumerable))

  def sort_by(enumerable, key), do: sort_by(enumerable, key, :asc)

  def sort_by(enumerable, key, :asc) when is_function(key, 1),
    do: keyed_sort(enumerable, key, fn a, b -> a <= b end)

  def sort_by(enumerable, key, :desc) when is_function(key, 1),
    do: keyed_sort(enumerable, key, fn a, b -> a >= b end)

  def sort_by(enumerable, key, comparator) when :erlang.andalso(is_function(key, 1), is_function(comparator, 2)),
    do: keyed_sort(enumerable, key, comparator)

  def ascending_order(compare), do: fn a, b -> compare.(a, b) != :gt end
  def descending_order(compare), do: fn a, b -> compare.(a, b) != :lt end

  defp keyed_sort(enumerable, key, comparator) do
    reversed = EnumConsumers.reduce_while(enumerable, [], fn item, output ->
      {:cont, [{key.(item), item} | output]}
    end)

    ordered = :lists.sort(fn {a, _}, {b, _} -> comparator.(a, b) end, :lists.reverse(reversed))
    :lists.map(fn {_key, item} -> item end, ordered)
  end

  defp to_list(list) when is_list(list), do: list
  defp to_list(enumerable), do: :lists.reverse(reverse_items(enumerable))
  defp reverse_items(enumerable),
    do: EnumConsumers.reduce_while(enumerable, [], fn item, items -> {:cont, [item | items]} end)
end
