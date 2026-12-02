defmodule StdlibCalls.Ordsets do
  def calls do
    terms = [-1, 0, 1, 1.0, 2.0, :a, "a", {1}, {1.0}, [], [1]]
    raw = [[]] ++ Enum.map(terms, &[&1]) ++ for(a <- terms, b <- terms, do: [a, b])
    sets = Enum.uniq(Enum.map(raw, &:ordsets.from_list/1))
    replacements = fn
      value when is_float(value) -> false
      value when is_integer(value) -> true
      value -> {true, {value}}
    end

    basic = for list <- raw, name <- [:from_list, :is_set], do: {name, [list]}
    unary = for set <- sets, name <- [:to_list, :size, :is_empty], do: {name, [set]}
    elements = for set <- sets, element <- terms, name <- [:is_element, :add_element, :del_element],
      do: {name, [element, set]}
    pairs = for left <- sets, right <- sets, name <- [:is_equal, :is_subset, :is_disjoint, :subtract, :union, :intersection],
      do: {name, [left, right]}
    groups = for left <- sets, right <- sets, name <- [:union, :intersection],
      do: {name, [[left, right, [1.0, :a]]]}
    callbacks = Enum.flat_map(sets, fn set ->
      [
        {:fold, [fn value, acc -> [value | acc] end, [], set]},
        {:filter, [&is_number/1, set]},
        {:map, [fn value -> {value} end, set]},
        {:map, [fn _ -> :same end, set]},
        {:filtermap, [replacements, set]}
      ]
    end)

    [
      {:new, []},
      {:union, [[]]},
      {:intersection, [[]]},
      {:intersection, [[[]]]},
      {:is_empty, [:not_a_set]},
      {:is_set, [:not_a_set]},
      {:is_set, [[2, 1 | :improper]]},
      {:is_set, [[1, 2 | :improper]]},
      {:is_element, [1, [1 | :improper]]},
      {:is_element, [2, [1 | :improper]]},
      {:is_equal, [[1 | :improper], [1.0 | :improper]]},
      {:filter, [fn _ -> :not_a_boolean end, [1]]},
      {:filtermap, [fn _ -> :not_a_replacement end, [1]]}
      | basic ++ unary ++ elements ++ pairs ++ groups ++ callbacks
    ]
  end
end
