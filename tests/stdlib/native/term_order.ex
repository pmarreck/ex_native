# Ordered comparison of tuples, lists, maps, structs and unions, built
# natively and compared with BEAM's output (flake check stdlibNative).
# Erlang orders terms by class (number < atom < tuple < map < list <
# bitstring among these), then numbers by value, so 1 and 1.0 are equal in
# order, tuples by size and then element by element, lists element by
# element with a proper prefix first, and maps by size, then keys, then
# values in key order. Map keys compare exactly: every integer before every
# float, and -0.0 before 0.0.
defmodule NativeTermOrderPair do
  defstruct [:a, :b]
end

defmodule NativeTermOrderOther do
  defstruct [:a, :b]
end

defmodule NativeTermOrder do
  alias NativeTermOrderOther, as: Other
  alias NativeTermOrderPair, as: Pair

  def report(label, left, right) do
    IO.inspect({label, left < right, left <= right, left > right, left >= right})
  end

  def guarded(left, right) when left < right, do: :less
  def guarded(_left, _right), do: :not_less

  def main do
    report(:tuple_size, {1, 2}, {1})
    report(:tuple_elements, {1, :b}, {1, :a})
    report(:tuple_nested, {{1, 2}, 3}, {{1, 3}, 0})
    report(:tuple_equal_numbers, {1, 2}, {1.0, 2})
    report(:tuple_float_order, {2.5, :a}, {3, :a})
    report(:tuple_vs_number, {1}, 5)
    report(:tuple_vs_atom, {}, :zzz)
    report(:tuple_vs_list, {1}, [1])
    report(:tuple_vs_binary, {1}, "a")
    report(:lists, [1, 2, 3], [1, 2])
    report(:list_prefix, [1, 2], [1, 2, 0])
    report(:empty_list, [], [0])
    report(:empty_lists, [], [])
    report(:list_elements, [1, :a], [1, "a"])
    report(:charlists, ~c"abc", ~c"abd")
    report(:list_vs_binary, [1], "")
    report(:list_of_tuples, [{1, 2}], [{1, 2.5}])
    report(:keyword, [a: 1, b: 2], [a: 1, b: 1])
    report(:binaries_in_tuples, {"b"}, {"ab"})
    IO.inspect({guarded({1, 2}, {1, 3}), guarded([2], [1, 9])})
    IO.inspect(:lists.sort([{:b, 2}, {:a, 3}, {:a, 1}, {:c, 0}, {:a, 1.0}]))
    IO.inspect(:lists.sort([[3], [1, 2], [], [1], [1, 1, 1]]))
    IO.inspect(:lists.usort([{2, :x}, {1, :y}, {2, :x}]))
    IO.inspect(:lists.sort([{1}, :a, 3, "s", [2], {0, 0}, 2.5, []]))
    IO.inspect(Keyword.equal?([a: 1, b: 2], [b: 2, a: 1]))
    IO.inspect(Keyword.equal?([a: 1, b: 2], [b: 1, a: 1]))
    IO.inspect(Keyword.equal?([a: 1, a: 2], [a: 2, a: 1]))
    maps()
  end

  def maps do
    report(:map_size, %{a: 1}, %{a: 1, b: 2})
    report(:map_size_first, %{z: 1}, %{a: 1, b: 1})
    report(:map_keys, %{a: 9}, %{b: 0})
    report(:map_values, %{a: 1}, %{a: 2})
    report(:map_value_key_order, %{a: 2, b: 1}, %{a: 1, b: 2})
    report(:map_equal_numbers, %{a: 1}, %{a: 1.0})
    report(:map_integer_key_first, %{2 => :a}, %{1.0 => :a})
    report(:map_float_key_last, %{1.5 => :a}, %{2 => :a})
    report(:map_signed_zero_keys, %{-0.0 => 0}, %{0.0 => 0})
    report(:map_tuple_keys, %{{2} => 0}, %{{1.0} => 0})
    report(:map_insertion_order, Map.put(%{b: 1}, :a, 2), Map.put(%{a: 2}, :b, 0))
    report(:map_empty, %{}, %{a: 1})
    report(:map_vs_tuple, %{}, {1, 2, 3})
    report(:map_vs_list, %{a: 1}, [])
    report(:struct_values, %Pair{a: 1, b: 2}, %Pair{a: 1, b: 3})
    report(:struct_modules, %Pair{a: 1}, %Other{a: 0})
    report(:struct_vs_map, %Pair{a: 1, b: 2}, %{__struct__: Pair, a: 1, b: 2})
    report(:struct_vs_larger_map, %Pair{}, %{a: nil, b: nil, c: nil})
    report(:map_vs_struct, %{a: 0, b: 0, __struct__: 0}, %Pair{})
    sorted = Enum.sort([%{b: 1}, %{a: 2}, %{a: 1, b: 0}, %{}, %{a: 1}])
    IO.inspect(Enum.map(sorted, fn map -> {map_size(map), Map.get(map, :a), Map.get(map, :b)} end))
    mixed = :lists.sort([%{1.0 => 0, :a => 0}, %{2 => 0, :a => 0}, %{1 => 0, :a => 0}])
    IO.inspect(Enum.map(mixed, fn map -> {Map.has_key?(map, 1), Map.has_key?(map, 2), Map.has_key?(map, 1.0)} end))
    IO.inspect(Enum.sort([%Pair{a: 2}, %Pair{a: 1, b: 9}, %Pair{a: 1, b: 3}]))
  end
end
