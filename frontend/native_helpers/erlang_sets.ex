defmodule ExNative.Std.Erlang.Sets do
  @moduledoc false

  # Version 2 stores elements as map keys with exact numeric identity.
  def new, do: %{}
  def from_list(elements), do: :maps.from_keys(elements, [])

  # Give the unordered set a reproducible list representation. Exact key
  # order keeps integers and floats distinct, even inside composite keys.
  def to_list(set) when is_map(set) do
    :lists.sort(&key_order/2, :maps.keys(set))
  end

  defp key_order(left, right), do: :erts_internal.cmp_term(left, right) <= 0

  def size(set) when is_map(set), do: map_size(set)
  def is_empty(set) when is_map(set), do: map_size(set) == 0

  def is_element(element, set) when is_map(set), do: :maps.is_key(element, set)
  def add_element(element, set) when is_map(set), do: :maps.put(element, [], set)
  def del_element(element, set) when is_map(set), do: :maps.remove(element, set)

  def union(left, right) when is_map(left) and is_map(right), do: :maps.merge(left, right)

  def intersection(left, right) when is_map(left) and is_map(right) do
    :maps.intersect(left, right)
  end

  def subtract(left, right) when is_map(left) and is_map(right) do
    if map_size(left) < map_size(right) do
      :lists.foldl(
        fn key, acc ->
          if :maps.is_key(key, right), do: :maps.remove(key, acc), else: acc
        end,
        left,
        :maps.keys(left)
      )
    else
      :lists.foldl(&:maps.remove/2, left, :maps.keys(right))
    end
  end

  def is_subset(left, right) when is_map(left) and is_map(right) do
    map_size(left) <= map_size(right) and contains_all(:maps.keys(left), right)
  end

  defp contains_all([], _set), do: true

  defp contains_all([element | rest], set) do
    :maps.is_key(element, set) and contains_all(rest, set)
  end

  def is_disjoint(left, right) when is_map(left) and is_map(right) do
    if map_size(left) < map_size(right) do
      contains_none(:maps.keys(left), right)
    else
      contains_none(:maps.keys(right), left)
    end
  end

  defp contains_none([], _set), do: true

  defp contains_none([element | rest], set) do
    not :maps.is_key(element, set) and contains_none(rest, set)
  end

  def filter(predicate, set) when is_function(predicate, 1) and is_map(set) do
    from_list(:lists.filter(predicate, :maps.keys(set)))
  end
end
