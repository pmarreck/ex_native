defmodule StdlibCalls.Orddict do
  def calls do
    keys = [-1, 0, 1, 1.0, 2.0, :a, "a", {1}, {1.0}, [], [1]]
    first = Enum.map(keys, &{&1, 1})
    later = Enum.map(keys, &{&1, 2})
    raw = [[]] ++ Enum.map(first, &[&1]) ++ for(a <- first, b <- later, do: [a, b])
    dictionaries = Enum.uniq(Enum.map(raw, &:orddict.from_list/1))
    rewrite = fn value -> {:rewritten, value} end

    conversions = for pairs <- raw, do: {:from_list, [pairs]}
    inspection = for dict <- dictionaries, name <- [:size, :is_empty, :to_list, :fetch_keys],
      do: {name, [dict]}
    lookups = for dict <- dictionaries, key <- keys, name <- [:fetch, :find, :is_key, :take, :erase],
      do: {name, [key, dict]}
    updates = for dict <- dictionaries, key <- keys, call <- [
      {:store, [key, :replacement, dict]},
      {:update, [key, rewrite, dict]},
      {:update, [key, rewrite, :missing, dict]},
      {:update_counter, [key, -2, dict]}
    ], do: call
    merges = for first_dict <- dictionaries, second_dict <- dictionaries,
      do: {:merge, [fn key, left, right -> {key, left, right} end, first_dict, second_dict]}
    callbacks = for dict <- dictionaries, call <- [
      {:fold, [fn key, value, acc -> [{key, value} | acc] end, [], dict]},
      {:map, [fn key, value -> {key, value} end, dict]},
      {:filter, [fn key, value -> is_number(key) and value > 1 end, dict]}
    ], do: call
    appends = for key <- keys, dict <- [[], [{1, [:first]}]], call <- [
      {:append, [key, :second, dict]},
      {:append_list, [key, [:third, :fourth], dict]}
    ], do: call

    [
      {:new, []},
      {:append, [1, :new, [{1, :non_list}]]},
      {:append, [1, :new, [{1, [1 | :improper]}]]},
      {:filter, [fn _key, _value -> :not_a_boolean end, [{1, :value}]]},
      {:map, [:invalid_callback, []]},
      {:update, [1.0, :unused_callback, :initial, []]}
      | conversions ++ inspection ++ lookups ++ updates ++ merges ++ callbacks ++ appends
    ]
  end
end
