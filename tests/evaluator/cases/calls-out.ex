# The functions of :lists and :maps macros call, run natively: on lists,
# with functions passed to them, on keyed tuples, and on maps whose keys
# Erlang keeps in term order; and what :maps raises.
defmodule EvalCase.Lists do
  def run do
    l = id([3, 1, 2, 1.0])
    pairs = id([{:a, 1}, {:b, 2}, {1.0, :float}])

    [
      :lists.reverse(l),
      :lists.reverse(l, [:tail]),
      :lists.member(1.0, l),
      :lists.member(4, l),
      :lists.member(2.0, l),
      :lists.delete(1, l),
      :lists.keyfind(:b, 1, pairs),
      :lists.keyfind(1, 1, pairs),
      :lists.keyfind(:z, 1, pairs),
      :lists.keymember(:a, 1, pairs),
      :lists.keydelete(:a, 1, pairs),
      :lists.keyreplace(:b, 1, pairs, {:b, 20}),
      :lists.keystore(:c, 1, pairs, {:c, 3}),
      :lists.keytake(:b, 1, pairs),
      :lists.keysort(2, [{:x, 3}, {:y, 1}, {:z, 2}]),
      :lists.append([1], [2, 3]),
      :lists.append([[1], [], [2, 3]]),
      :lists.flatten([1, [2, [3, []], 4]]),
      :lists.sort(l),
      :lists.usort([3, 1, 2, 1, 3]),
      :lists.usort([1, 1.0, 2.0, 2]),
      :lists.seq(1, 5),
      :lists.seq(10, 1, -3),
      :lists.nth(2, l),
      :lists.nthtail(2, l),
      :lists.last(l),
      :lists.droplast(l),
      :lists.sum([1, 2, 3.5]),
      :lists.max(l),
      :lists.min(l),
      :lists.zip([1, 2], [:a, :b]),
      :lists.unzip([{1, :a}, {2, :b}]),
      :lists.split(2, l),
      :lists.sublist(l, 2),
      :lists.duplicate(3, :x),
      :lists.prefix([3, 1], l),
      :lists.suffix([2], l),
      :lists.subtract([1, 2, 3, 2], [2]),
      :lists.enumerate([:a, :b]),
      :lists.uniq([1, 2, 1, 1.0])
    ]
  end

  defp id(x), do: x
end

defmodule EvalCase.ListsWithFunctions do
  def run do
    l = id([1, 2, 3, 4])

    [
      :lists.foldl(fn x, acc -> [x | acc] end, [], l),
      :lists.foldr(fn x, acc -> [x | acc] end, [], l),
      :lists.map(fn x -> x * 10 end, l),
      :lists.flatmap(fn x -> [x, x] end, [1, 2]),
      :lists.filter(fn x -> rem(x, 2) == 0 end, l),
      :lists.partition(fn x -> x > 2 end, l),
      :lists.takewhile(fn x -> x < 3 end, l),
      :lists.dropwhile(fn x -> x < 3 end, l),
      :lists.splitwith(fn x -> x < 3 end, l),
      :lists.any(fn x -> x > 3 end, l),
      :lists.all(fn x -> x > 3 end, l),
      :lists.foreach(fn x -> x end, l),
      :lists.mapfoldl(fn x, acc -> {x * 2, acc + x} end, 0, l)
    ]
  end

  defp id(x), do: x
end

defmodule EvalCase.Maps do
  def run do
    m = id(%{1 => :one, 2 => :two, "three" => 3})

    [
      :maps.get(1, m),
      :maps.get(9, m, :default),
      :maps.find(2, m),
      :maps.find(9, m),
      :maps.is_key("three", m),
      :maps.put(4, :four, m),
      :maps.update(1, :uno, m),
      :maps.update_with(2, fn v -> {v} end, m),
      :maps.update_with(9, fn v -> {v} end, :new, m),
      :maps.remove(1, m),
      :maps.merge(m, %{1 => :replaced, 5 => :five}),
      :maps.size(m),
      :maps.new(),
      :maps.from_list([{:a, 1}, {:b, 2}, {:a, 3}]),
      :maps.to_list(m),
      :maps.keys(m),
      :maps.values(m),
      :maps.fold(fn k, v, acc -> [{k, v} | acc] end, [], m),
      :maps.map(fn _k, v -> {v} end, m),
      :maps.filter(fn k, _v -> is_integer(k) end, m),
      :maps.with([1, "three", 7], m),
      :maps.without([1], m)
    ]
  end

  defp id(x), do: x
end

defmodule EvalCase.MapsRaise do
  def run do
    m = id(%{1 => :one})

    [
      caught(fn -> :maps.get(9, m) end),
      caught(fn -> :maps.get(1, id(:not_a_map)) end),
      caught(fn -> :maps.update(9, :x, m) end),
      caught(fn -> :maps.merge(m, id(3)) end),
      rescued(fn -> :maps.get(9, m) end),
      rescued(fn -> :maps.update(9, :x, m) end),
      caught(fn -> :erlang.error({:badkey, :k, id(:not_a_map)}) end)
    ]
  end

  defp caught(fun) do
    try do
      fun.()
    catch
      kind, reason -> {kind, reason}
    end
  end

  defp rescued(fun) do
    try do
      fun.()
    rescue
      exception -> exception
    end
  end

  defp id(x), do: x
end

defmodule EvalCase.Generation do
  def run do
    [
      String.ends_with?("truncated...", "..."),
      String.ends_with?("not truncated", "..."),
      String.ends_with?(<<255>>, <<>>),
      String.ends_with?("é", <<169>>),
      Enum.zip([:ab, :cd, :extra], 2..1//-1),
      Enum.with_index([:red, :green, :blue]),
      Enum.with_index(3..1//-1, 9_223_372_036_854_775_807),
      Enum.with_index([:a, :b], fn value, i -> {i, value} end),
      Range.new(2, 2),
      Range.new(4, 1, -2),
      Enum.to_list(Range.new(1, 4, -1)),
      Enum.to_list(Range.new(1, 18_446_744_073_709_551_617, 18_446_744_073_709_551_616)),
      Enum.flat_map(1..3, fn n -> 1..n end),
      Enum.flat_map([[], [1], [[2]]], fn list -> list end),
      Enum.flat_map(Enum.with_index([:red, :blue]), fn {color, i} ->
        [{color, 30 + i}, {:"light_#{color}", 90 + i}]
      end),
      Enum.map(1..3, fn n -> n * n end),
      :math.log(10),
      :crypto.mod_pow(0, 2, 5),
      :crypto.mod_pow(2, 0, 1),
      :crypto.mod_pow(2, 8, 257),
      :crypto.mod_pow(2, 64, 1_000_003),
      :crypto.bytes_to_integer(<<0, 1, 2, 3, 4, 5, 6, 7, 8, 9>>)
    ]
  end
end
