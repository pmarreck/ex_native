# Ordered comparison of tuples, lists and unions, built natively and
# compared with BEAM's output (flake check stdlibNative). Erlang orders
# terms by class (number < atom < tuple < list < bitstring among these),
# then numbers by value, so 1 and 1.0 are equal in order, tuples by size
# and then element by element, and lists element by element with a proper
# prefix first.
defmodule NativeTermOrder do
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
  end
end
