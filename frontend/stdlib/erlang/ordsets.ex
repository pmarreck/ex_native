defmodule ExNative.Std.Erlang.Ordsets do
  @moduledoc false

  def new, do: []
  def to_list(set), do: set
  def from_list(list), do: :lists.usort(list)
  def size(set), do: length(set)
  def is_empty(set), do: set === []
  def is_equal([], right) when is_list(right), do: right === []
  def is_equal([_ | _] = left, right) when is_list(right), do: left == right

  def is_set([]), do: true
  def is_set([first | rest]), do: ordered?(first, rest)
  def is_set(_other), do: false

  defp ordered?(_previous, []), do: true
  defp ordered?(previous, [next | rest]) when previous < next, do: ordered?(next, rest)
  defp ordered?(_previous, [_ | _]), do: false

  def is_element(value, [head | rest]) when head < value, do: is_element(value, rest)
  def is_element(value, [head | _]), do: head == value
  def is_element(_value, []), do: false

  def add_element(value, set), do: insert(value, set, [])

  defp insert(value, [head | rest], prefix) when head < value,
    do: insert(value, rest, [head | prefix])
  defp insert(value, [head | _] = set, prefix) when value < head,
    do: :lists.reverse(prefix, [value | set])
  defp insert(_value, [_ | _] = set, prefix), do: :lists.reverse(prefix, set)
  defp insert(value, [], prefix), do: :lists.reverse(prefix, [value])

  def del_element(value, set), do: delete(value, set, [])

  defp delete(value, [head | rest], prefix) when head < value,
    do: delete(value, rest, [head | prefix])
  defp delete(value, [head | _] = set, prefix) when value < head,
    do: :lists.reverse(prefix, set)
  defp delete(_value, [_ | rest], prefix), do: :lists.reverse(prefix, rest)
  defp delete(_value, [], prefix), do: :lists.reverse(prefix, [])

  def union(sets), do: :lists.umerge(sets)
  def union(left, right), do: merge_union(left, right, [])


  # The side that supplied the smaller head leads the next comparison.
  # When two terms compare equal, keep the representation on the leading
  # side. This is observable for integers and floats, including inside tuples.
  defp merge_union([], right, acc), do: :lists.reverse(acc, right)
  defp merge_union(left, [], acc), do: :lists.reverse(acc, left)
  defp merge_union([a | as], [b | _] = right, acc) when a < b,
    do: merge_union(as, right, [a | acc])
  defp merge_union([a | _] = left, [b | bs], acc) when b < a,
    do: merge_union(bs, left, [b | acc])
  defp merge_union([a | as], [_ | bs], acc), do: merge_union(as, bs, [a | acc])

  def intersection([set | rest]), do: combine_intersection(rest, set)
  def intersection(left, right), do: merge_intersection(left, right, [])

  defp combine_intersection([], acc), do: acc
  defp combine_intersection([set | rest], acc), do: combine_intersection(rest, intersection(acc, set))

  defp merge_intersection([], _right, acc), do: :lists.reverse(acc)
  defp merge_intersection(_left, [], acc), do: :lists.reverse(acc)
  defp merge_intersection([a | as], [b | _] = right, acc) when a < b,
    do: merge_intersection(as, right, acc)
  defp merge_intersection([a | _] = left, [b | bs], acc) when b < a,
    do: merge_intersection(bs, left, acc)
  defp merge_intersection([a | as], [_ | bs], acc), do: merge_intersection(as, bs, [a | acc])

  def subtract(left, right), do: merge_subtraction(left, right, [])

  defp merge_subtraction([], _right, acc), do: :lists.reverse(acc)
  defp merge_subtraction(left, [], acc), do: :lists.reverse(acc, left)
  defp merge_subtraction([a | as], [b | _] = right, acc) when a < b,
    do: merge_subtraction(as, right, [a | acc])
  defp merge_subtraction([a | _] = left, [b | bs], acc) when b < a,
    do: merge_subtraction(left, bs, acc)
  defp merge_subtraction([_ | as], [_ | bs], acc), do: merge_subtraction(as, bs, acc)

  def is_subset([], _right), do: true
  def is_subset(_left, []), do: false
  def is_subset([a | _], [b | _]) when a < b, do: false
  def is_subset([a | _] = left, [b | bs]) when b < a, do: is_subset(left, bs)
  def is_subset([_ | as], [_ | bs]), do: is_subset(as, bs)

  def is_disjoint([], _right), do: true
  def is_disjoint(_left, []), do: true
  def is_disjoint([a | as], [b | _] = right) when a < b, do: is_disjoint(as, right)
  def is_disjoint([a | _] = left, [b | bs]) when b < a, do: is_disjoint(left, bs)
  def is_disjoint([_ | _], [_ | _]), do: false

  def fold(fun, acc, set), do: :lists.foldl(fun, acc, set)
  def filter(fun, set), do: :lists.filter(fun, set)
  def map(fun, set), do: from_list(:lists.map(fun, set))
  def filtermap(fun, set), do: from_list(:lists.filtermap(fun, set))
end
