# Calls for checking ExNative's lists against Erlang's (differential.exs):
# generated lists of integers, floats equal to them, atoms, tuples and nested
# lists, sorted lists, tuple lists for the key functions, improper lists and
# non-lists, predicates that return non-booleans, and edge positions, through
# every function.
defmodule StdlibCalls.Lists do
  def calls do
    lists = for(seed <- 1..40, do: list(seed)) ++ for(seed <- 1..20, do: ints(seed))
    sorted = for seed <- 1..10, do: Enum.sort(ints(seed + 100))
    odd = [[], [1 | 2], [:a, [:b | :c]], [3, 2, 1], [1, 1.0, 1], :atom]
    tuple_lists = for(seed <- 1..12, do: tuples(seed)) ++ [[{1, :a} | :t], :not_list]
    seconds = Enum.take(sorted, 4) ++ [[], [1 | 2], [2, 1.0]]
    tuples = Enum.take(tuple_lists, 4) ++ Enum.take(tuple_lists, -2)

    general =
      Stream.flat_map(lists ++ sorted ++ odd, fn l1 ->
        for l2 <- seconds, t <- tuples, n <- [0, 1, 2, 3, -1, 1.0, :a], x <- [1, 2.0, :a], call <- calls(l1, l2, t, n, x),
            do: call
      end)

    Stream.concat(general, bif_calls())
  end

  # The functions that are built in on BEAM, with keys that compare equal but
  # not exactly, positions beyond the largest small integer, and lists that
  # end improperly or are not lists, which decide each ArgumentError line.
  defp bif_calls do
    :rand.seed(:exsss, {7, 11, 13})
    keys = [:a, :b, 1, 1.0, 2, "a", {:a}, []]
    positions = [1, 2, 3, 0, -1, :x, 1.0, 2 ** 59 - 1, 2 ** 60, 2 ** 70]
    element = fn -> Enum.random([{:a}, {:a, 1}, {:b, 2}, {1.0, :x}, {1, :y}, :a, 1, {}, {:a, :b, :c}, [:a]]) end

    lists =
      [[], [{:a}], [{:a, 1}, {:b, 2}], [{1.0, :x}], [{:a} | :tail], [{:z} | :tail], :not_a_list, "abc", [1 | 2]] ++
        for(_ <- 1..12, do: for(_ <- 0..:rand.uniform(5), do: element.()))

    for(key <- keys, n <- positions, list <- lists, name <- [:keymember, :keyfind, :keysearch], do: {name, [key, n, list]}) ++
      for(value <- [1, 1.0, :a, {:a}, 3], list <- lists, do: {:member, [value, list]}) ++
      for(list <- lists, tail <- [[], [:t], :tail], do: {:reverse, [list, tail]})
  end

  defp list(seed) do
    :rand.seed(:exsss, {seed, seed * 5 + 3, seed * 17 + 1})
    for _ <- List.duplicate(nil, :rand.uniform(7) - 1), do: Enum.random([1, 2, 3, 1.0, 2.0, :a, :b, {1, :x}, {2, :y}, [1], [[2]], []])
  end

  defp ints(seed) do
    :rand.seed(:exsss, {seed, seed * 9 + 2, seed * 3 + 4})
    for _ <- List.duplicate(nil, :rand.uniform(6) - 1), do: :rand.uniform(5)
  end

  defp tuples(seed) do
    :rand.seed(:exsss, {seed, seed * 11 + 6, seed * 7 + 8})
    for _ <- List.duplicate(nil, :rand.uniform(6) - 1), do: Enum.random([{1, :a}, {2, :b}, {1.0, :c}, {3, :d, :e}, {2}, :x])
  end

  defp calls(l1, l2, t, n, x) do
    even = fn v -> is_integer(v) and rem(v, 2) == 0 end
    bad = fn _ -> :maybe end
    le = fn a, b -> a <= b end
    add = fn a, b -> {a, b} end
    fm = fn v -> if is_integer(v), do: {true, v * 10}, else: v == :a end
    mf = fn v, acc -> {{v}, [v | acc]} end

    [
      {:all, [even, l1]}, {:all, [bad, l1]}, {:any, [even, l1]}, {:any, [bad, l1]},
      {:append, [[l1, l2]]}, {:append, [[l1]]}, {:append, [[]]}, {:append, [l1, l2]}, {:append, [l1, x]},
      {:concat, [[:a, 1, 2.5, ~c"x"]]}, {:concat, [l1]}, {:delete, [x, l1]}, {:droplast, [l1]},
      {:dropwhile, [even, l1]}, {:dropwhile, [bad, l1]}, {:duplicate, [n, x]},
      {:enumerate, [l1]}, {:enumerate, [n, l1]}, {:enumerate, [n, 2, l1]}, {:enumerate, [n, -1, l1]},
      {:filter, [even, l1]}, {:filter, [bad, l1]}, {:filtermap, [fm, l1]}, {:filtermap, [bad, l1]},
      {:flatlength, [l1]}, {:flatmap, [fn v -> [v, v] end, l1]}, {:flatmap, [fn v -> v end, l1]},
      {:flatten, [l1]}, {:flatten, [l1, l2]}, {:flatten, [l1, x]}, {:foldl, [add, 0, l1]}, {:foldr, [add, 0, l1]},
      {:foreach, [fn _ -> :ok end, l1]}, {:join, [x, l1]}, {:keydelete, [x, n, t]}, {:keyfind, [x, n, t]},
      {:keymap, [fn v -> {v} end, n, t]}, {:keymember, [x, n, t]}, {:keymerge, [n, t, l2]},
      {:keyreplace, [x, n, t, {:new}]}, {:keyreplace, [x, n, t, :new]}, {:keysearch, [x, n, t]},
      {:keysort, [n, t]}, {:keystore, [x, n, t, {:new}]}, {:keytake, [x, n, t]}, {:last, [l1]},
      {:map, [fn v -> {v} end, l1]}, {:mapfoldl, [mf, [], l1]}, {:mapfoldr, [mf, [], l1]},
      {:max, [l1]}, {:min, [l1]}, {:member, [x, l1]}, {:merge, [[l1, l2]]}, {:merge, [l1, l2]},
      {:merge, [le, l1, l2]}, {:merge3, [l1, l2, l1]}, {:nth, [n, l1]}, {:nthtail, [n, l1]},
      {:partition, [even, l1]}, {:partition, [bad, l1]}, {:prefix, [l1, l2]}, {:prefix, [l2, l1]},
      {:reverse, [l1]}, {:reverse, [l1, l2]}, {:reverse, [l1, x]}, 
      
      
      {:search, [even, l1]}, {:search, [bad, l1]}, {:seq, [n, x]}, {:seq, [n, x, 1]}, {:seq, [x, n, -1]},
      {:seq, [n, x, 2]}, {:seq, [n, n, 0]}, {:seq, [n, x, 0]}, {:sort, [l1]}, {:sort, [le, l1]},
      {:sort, [fn a, b -> a >= b end, l1]}, {:split, [n, l1]}, {:splitwith, [even, l1]}, {:splitwith, [bad, l1]},
      {:sublist, [l1, n]}, {:sublist, [l1, n, 2]}, {:sublist, [l1, 2, n]}, {:subtract, [l1, l2]},
      {:suffix, [l1, l2]}, {:suffix, [l2, l1]}, {:sum, [l1]}, {:takewhile, [even, l1]}, {:takewhile, [bad, l1]},
      {:ukeymerge, [n, t, l2]}, {:ukeysort, [n, t]}, {:umerge, [[l1, l2]]}, {:umerge, [l1, l2]},
      {:umerge, [le, l1, l2]}, {:umerge3, [l1, l2, l1]}, {:uniq, [l1]}, {:uniq, [fn v -> is_number(v) end, l1]},
      {:unzip, [t]}, {:unzip3, [t]}, {:usort, [l1]}, {:usort, [le, l1]}, {:usort, [fn a, b -> a == b end, l1], :outside_contract},
      {:zf, [fm, l1]}, {:zip, [l1, l2]}, {:zip, [l1, l2, :trim]}, {:zip, [l1, l2, {:pad, {:p, :q}}]},
      {:zip3, [l1, l2, l1]}, {:zip3, [l1, l2, l1, :trim]}, {:zip3, [l1, l2, t, {:pad, {:p, :q, :r}}]},
      {:zipwith, [add, l1, l2]}, {:zipwith, [add, l1, l2, :trim]}, {:zipwith, [add, l1, l2, {:pad, {:p, :q}}]},
      {:zipwith3, [fn a, b, c -> {a, b, c} end, l1, l2, l1]},
      {:zipwith3, [fn a, b, c -> {a, b, c} end, l1, l2, t, :trim]},
      {:zipwith3, [fn a, b, c -> {a, b, c} end, l1, l2, t, {:pad, {:p, :q, :r}}]}
    ]
  end

end
