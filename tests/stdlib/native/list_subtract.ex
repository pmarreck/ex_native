# List subtraction (--/2) built natively, compared with BEAM's output (flake
# check stdlibNative): each element on the right removes the first exactly
# equal element on the left, so duplicates go in order, 1.0 does not remove
# 1, and elements of every layout compare as terms.
defmodule NativeListSubtract do
  def subtract(left, right), do: left -- right

  def main do
    IO.inspect(subtract([1, 2, 3, 2, 1], [2, 1]))
    IO.inspect(subtract([1, 2, 3, 2, 1], [2, 1, 1, 1]))
    IO.inspect(subtract([1, 1.0, 2], [1.0]))
    IO.inspect(subtract([1.0, 1, 2.0], [1, 2]))
    IO.inspect(subtract([], [1, 2]))
    IO.inspect(subtract([1, 2], []))
    IO.inspect(subtract(~c"hello world", ~c"lo"))
    IO.inspect(subtract([a: 1, b: 2, a: 3], [a: 3, c: 4]))
    IO.inspect(subtract(["a", "b", "a", "c"], ["a", "c", "d"]))
    IO.inspect(subtract([1, :a, "b", :a, 2.5], [:a, "b", 2.5]))
    IO.inspect(subtract([[1], [2], [1, 2], []], [[2], []]))
    IO.inspect(subtract([{1, "x"}, {2, "y"}, {1, "x"}], [{1, "x"}]))
    IO.inspect(subtract([%{a: 1}, %{a: 2}, %{a: 1}], [%{a: 1}]))
    IO.inspect(subtract([1, 2, 3], [3, 2, 1]))
    IO.inspect([1, 2, 3] -- [2] -- [2])
    evens = subtract(:lists.seq(1, 2000), :lists.seq(1, 2000, 2))
    IO.inspect({length(evens), :lists.sum(evens), hd(evens), :lists.last(evens)})
  end
end
