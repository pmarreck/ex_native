defmodule StdlibCalls.List do
  def compare(left, right) when left < right, do: :lt
  def compare(left, right) when left > right, do: :gt
  def compare(_left, _right), do: :eq

  @lists [[], [1], [1.0, 1], [2, 1, 3, 2], [:a, :b, :a], [[:a], []], [nil, false, :value]]
  @values [nil, false, :a, 1, 1.0, [1], "new"]
  @indices -7..7

  def calls do
    endpoints =
      for list <- @lists ++ [[1 | :tail], :invalid],
          name <- [:first, :first!, :last, :last!, :improper?, :wrap],
          do: {name, [list]}

    defaults = for list <- @lists, value <- @values, name <- [:first, :last], do: {name, [list, value]}
    duplicates = for value <- @values, count <- 0..4, do: {:duplicate, [value, count]}
    flatten = for list <- @lists, tail <- @lists, do: {:flatten, [list, tail]}
    flatten = flatten ++ for(list <- @lists, do: {:flatten, [list]})

    positions =
      for list <- @lists, index <- @indices, reduce: [] do
        calls ->
          [
            {:delete_at, [list, index]},
            {:insert_at, [list, index, :new]},
            {:pop_at, [list, index]},
            {:pop_at, [list, index, :missing]},
            {:replace_at, [list, index, :new]},
            {:update_at, [list, index, fn value -> {:updated, value} end]}
            | calls
          ]
      end

    comparisons =
      for list <- @lists, value <- @lists, name <- [:starts_with?, :ends_with?], do: {name, [list, value]}

    deletions = for list <- @lists, value <- @values, do: {:delete, [list, value]}
    folds = for list <- @lists, name <- [:foldl, :foldr], do: {name, [list, [], fn x, acc -> [x | acc] end]}
    printable = for point <- -1..128, reduce: [] do
      calls -> [{:ascii_printable?, [[point]]}, {:ascii_printable?, [[65, point], 1]}, {:ascii_printable?, [[65, point], 2]} | calls]
    end
    printable = printable ++ [{:ascii_printable?, [[65 | :tail]]}, {:ascii_printable?, [[65 | :tail], 1]}]

    compatibility = [{:zip, [[[1, 2], [:a]]]}, {:zip, [[{1, 2}, [:a, :b]]]}, {:zip, [[1..2, [:a, :b]]]}]
    endpoints ++ defaults ++ duplicates ++ flatten ++ positions ++ comparisons ++ deletions ++
      folds ++ printable ++ keys() ++ conversions() ++ edits() ++ compatibility
  end

  defp keys do
    lists = [[], [{1, :a}], [{2, :b}, {1, :a}, {1.0, :b}, {1, :c}, {2, :a}]]
    lookups =
      for list <- lists, key <- [:missing, :a, :b, 1, 1.0, 2], index <- 0..1, reduce: [] do
        calls ->
          [
            {:keyfind, [list, key, index]},
            {:keyfind, [list, key, index, :missing]},
            {:keyfind!, [list, key, index]},
            {:keymember?, [list, key, index]},
            {:keydelete, [list, key, index]},
            {:keytake, [list, key, index]},
            {:keyreplace, [list, key, index, {:new, :entry}]},
            {:keystore, [list, key, index, {:new, :entry}]}
            | calls
          ]
      end

    sorters = [:asc, :desc, __MODULE__, {:asc, __MODULE__}, {:desc, __MODULE__}, fn a, b -> a >= b end]
    sorts = for list <- lists, index <- 0..1, sorter <- sorters, do: {:keysort, [list, index, sorter]}
    lookups ++ sorts ++ for(list <- lists, index <- 0..1, do: {:keysort, [list, index]})
  end

  defp conversions do
    characters = [[], ~c"abc", ~c"ä🌢", [65, "bc"], [[], [65, [66]]], [65, :bad], ["a", 0x110000], [<<255>>], [<<195>>]]
    text = for list <- characters, name <- [:to_charlist, :to_string], do: {name, [list]}
    tuple = for list <- @lists ++ [[1 | :tail]], do: {:to_tuple, [list]}
    atoms = for list <- [~c"missing", ~c"Elixir", ~c"🌢 Elixir", [0x110000]], name <- [:to_atom, :to_existing_atom],
                do: {name, [list]}
    floats = for list <- [~c"1.0", ~c"2.2017764e+0", ~c"-0.0", ~c"1", ~c"NaN", ~c"0.5x"], do: {:to_float, [list]}
    integers = for list <- [[], ~c"+0", ~c"-17", ~c"3FF", ~c"12x", ~c"1_000", ~c" 1", ~c"99999999999999999999999999"],
                   base <- [2, 10, 16, 36, 37], do: {:to_integer, [list, base]}
    text ++ tuple ++ atoms ++ floats ++ integers ++ [{:to_integer, [~c"-123"]}, {:to_integer, [~c"12x"]}]
  end

  defp edits do
    short = for length <- 1..4, bits <- 0..(2 ** length - 1) do
      for index <- 0..(length - 1), do: rem(div(bits, 2 ** index), 2)
    end
    cases = [[] | short]
    flat = for a <- cases, b <- cases, do: {:myers_difference, [a, b]}
    flat ++ [
      {:myers_difference, [[1, 4, 2, 3], [1, 2, 3, 4]]},
      {:myers_difference, [[1], [1.0]]},
      {:myers_difference, [["a", "db", "c"], ["a", "bc"], &String.myers_difference/2]},
      {:myers_difference, [[1, 2], [2, 1], fn _, _ -> nil end]},
      {:myers_difference, [[1, 2], [2, 1], fn a, b -> [{:replace, {a, b}}] end]}
    ]
  end
end
