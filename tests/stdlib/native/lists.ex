# Every documented lists function on ordinary input, built natively from
# ExNative's own lists and compared with BEAM's output (flake check
# stdlibNative), so a function that no longer compiles natively, or answers
# differently, fails the suite. The BEAM differential (differential.exs)
# covers malformed input. Not yet native, and left out (PLAN): keymap/3
# passes a tuple element whose type the analysis cannot narrow to its
# function.
defmodule NativeStdlibLists do
  def main do
    ints = [3, 1, 2, 3]
    pairs = [{:b, 2}, {:a, 1}, {:c, 3}]
    IO.inspect(:lists.all(fn x -> x > 0 end, ints))
    IO.inspect(:lists.any(fn x -> x > 2 end, ints))
    IO.inspect(:lists.append([[1], [2, 3]]))
    IO.inspect(:lists.append([1], [2]))
    IO.inspect(:lists.concat([:a, 1, ~c"b", :"ü"]))
    IO.inspect(:lists.concat([:a, 1.5, -2.0e-10]))
    IO.inspect(:lists.delete(3, ints))
    IO.inspect(:lists.droplast(ints))
    IO.inspect(:lists.dropwhile(fn x -> x > 2 end, ints))
    IO.inspect(:lists.duplicate(3, :x))
    IO.inspect(:lists.enumerate(ints))
    IO.inspect(:lists.enumerate(0, ints))
    IO.inspect(:lists.enumerate(1, 2, ints))
    IO.inspect(:lists.filter(fn x -> x > 1 end, ints))
    IO.inspect(:lists.filtermap(fn x -> if x > 2, do: {true, x * 10}, else: x == 1 end, ints))
    IO.inspect(:lists.flatlength([1, [2, [3]]]))
    IO.inspect(:lists.flatmap(fn x -> [x, x] end, ints))
    IO.inspect(:lists.flatten([1, [2, [3]]]))
    IO.inspect(:lists.flatten([1, [2]], [9]))
    IO.inspect(:lists.foldl(fn x, acc -> x + acc end, 0, ints))
    IO.inspect(:lists.foldr(fn x, acc -> [x | acc] end, [], ints))
    IO.inspect(:lists.foreach(fn x -> x end, ints))
    IO.inspect(:lists.join(0, ints))
    IO.inspect(:lists.keydelete(:a, 1, pairs))
    IO.inspect(:lists.keyfind(:c, 1, pairs))
    IO.inspect(:lists.keymember(:z, 1, pairs))
    IO.inspect(:lists.keymerge(1, [{:a, 1}, {:c, 3}], [{:b, 2}]))
    IO.inspect(:lists.keyreplace(:b, 1, pairs, {:b, 20}))
    IO.inspect(:lists.keysearch(:a, 1, pairs))
    IO.inspect(:lists.keysort(1, pairs))
    IO.inspect(:lists.keystore(:d, 1, pairs, {:d, 4}))
    IO.inspect(:lists.keytake(:b, 1, pairs))
    IO.inspect(:lists.last(ints))
    IO.inspect(:lists.map(fn x -> x * 2 end, ints))
    IO.inspect(:lists.mapfoldl(fn x, acc -> {x * 2, x + acc} end, 0, ints))
    IO.inspect(:lists.mapfoldr(fn x, acc -> {x * 2, x + acc} end, 0, ints))
    IO.inspect(:lists.max(ints))
    IO.inspect(:lists.member(2, ints))
    IO.inspect(:lists.merge([[1, 4], [2, 3]]))
    IO.inspect(:lists.merge([1, 4], [2, 3]))
    IO.inspect(:lists.merge(fn a, b -> a >= b end, [4, 1], [3, 2]))
    IO.inspect(:lists.merge3([1], [2], [0]))
    IO.inspect(:lists.min(ints))
    IO.inspect(:lists.nth(2, ints))
    IO.inspect(:lists.nthtail(2, ints))
    IO.inspect(:lists.partition(fn x -> x > 1 end, ints))
    IO.inspect(:lists.prefix([3, 1], ints))
    IO.inspect(:lists.reverse(ints))
    IO.inspect(:lists.reverse(ints, [9]))
    # Reversing onto an improper tail: the accumulator widens to an improper
    # list once instead of growing a new layout at every step.
    IO.inspect(:lists.reverse(ints, :tail))
    IO.inspect(:lists.reverse(ints, [4 | :tail]))
    IO.inspect(:lists.reverse([], :tail))
    IO.inspect(:lists.search(fn x -> x < 3 end, ints))
    IO.inspect(:lists.seq(1, 5))
    IO.inspect(:lists.seq(10, 1, -3))
    IO.inspect(:lists.sort(ints))
    IO.inspect(:lists.sort(fn a, b -> a >= b end, ints))
    IO.inspect(:lists.split(2, ints))
    IO.inspect(:lists.splitwith(fn x -> x > 2 end, ints))
    IO.inspect(:lists.sublist(ints, 2))
    IO.inspect(:lists.sublist(ints, 2, 2))
    IO.inspect(:lists.suffix([2, 3], ints))
    IO.inspect(:lists.sum(ints))
    IO.inspect(:lists.subtract([1, 2, 3, 2, 1], [2, 1]))
    IO.inspect(:lists.subtract(~c"abcab", ~c"ba"))
    IO.inspect(:lists.takewhile(fn x -> x > 2 end, ints))
    IO.inspect(:lists.ukeymerge(1, [{:a, 1}], [{:a, 2}, {:b, 2}]))
    IO.inspect(:lists.ukeysort(1, [{:b, 2}, {:a, 1}, {:b, 3}]))
    IO.inspect(:lists.umerge([[1, 3], [2, 3]]))
    IO.inspect(:lists.umerge([1, 3], [2, 3]))
    IO.inspect(:lists.umerge(fn a, b -> a >= b end, [3, 1], [3, 2]))
    IO.inspect(:lists.umerge3([1], [1, 2], [0]))
    IO.inspect(:lists.uniq(ints))
    IO.inspect(:lists.uniq(fn x -> rem(x, 2) end, ints))
    IO.inspect(:lists.unzip([{1, :a}, {2, :b}]))
    IO.inspect(:lists.unzip3([{1, :a, "x"}, {2, :b, "y"}]))
    IO.inspect(:lists.usort(ints))
    IO.inspect(:lists.usort(fn a, b -> a >= b end, ints))
    IO.inspect(:lists.zip([1, 2], [:a, :b]))
    IO.inspect(:lists.zip([1, 2, 3], [:a, :b], :trim))
    IO.inspect(:lists.zip3([1], [:a], ["x"]))
    IO.inspect(:lists.zip3([1, 2], [:a], ["x"], {:pad, {0, :z, ""}}))
    IO.inspect(:lists.zipwith(fn a, b -> a + b end, [1, 2], [10, 20]))
    IO.inspect(:lists.zipwith(fn a, b -> a + b end, [1, 2], [10], {:pad, {0, 0}}))
    IO.inspect(:lists.zipwith3(fn a, b, c -> a + b + c end, [1], [2], [3]))
    IO.inspect(:lists.zipwith3(fn a, b, c -> a + b + c end, [1, 2], [2], [3], :trim))
    # The built-in functions report their arguments as Erlang does.
    for {label, fun} <- [
          {"keyfind", fn -> :lists.keyfind(:z, 1, [{:a} | :tail]) end},
          {"keymember", fn -> :lists.keymember(:a, 0, [{:a}]) end},
          {"keysearch", fn -> :lists.keysearch(:z, 1, :not_a_list) end},
          {"reverse", fn -> :lists.reverse([1 | 2], []) end}
        ] do
      try do
        fun.()
        IO.puts(label <> ": no error")
      rescue
        error in ArgumentError -> IO.puts(label <> ": " <> Exception.message(error))
      end
    end
    IO.inspect({:lists.member(2, [1, 2, 3]), :lists.member(4, [1, 2, 3]), :lists.member(:a, [])})
    IO.inspect(:lists.zf(fn value -> value > 1 end, [1, 2, 3]))
    large_unique_sorts()
  end

  defp large_unique_sorts do
    values = for value <- 1..64_000, do: value
    ascending = :lists.usort(values)
    descending = :lists.usort(fn left, right -> left >= right end, values)
    IO.inspect({length(ascending), List.first(ascending), List.last(ascending)})
    IO.inspect({length(descending), List.first(descending), List.last(descending)})

    pairs = for index <- 1..128_000, do: {rem(index, 64_000), index}
    sorted = :lists.ukeysort(1, pairs)
    IO.inspect({length(sorted), List.first(sorted), List.last(sorted)})
  end
end
