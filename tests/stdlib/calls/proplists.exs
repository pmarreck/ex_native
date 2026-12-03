defmodule StdlibCalls.Proplists do
  def calls do
    entries = [:a, :b, :c, :false,
      {:a}, {:a, nil}, {:a, true}, {:a, false}, {:a, 1, :tail},
      {:b, 0}, {:b, [1, 2]}, {:b, [3 | :tail]},
      {1, :int}, {1.0, :float}, {{:complex}, 3}, {}, [:ignored], 3]
    properties = [[]] ++ Enum.map(entries, &[&1]) ++ for(a <- entries, b <- entries, do: [a, b])
    keys = [:a, :b, :c, 1, 1.0, {:complex}]
    exact_queries =
      for properties <- properties, key <- keys,
          name <- [:lookup, :lookup_all, :is_defined, :get_value, :get_bool,
                   :get_all_values, :append_values, :delete],
          do: {name, [key, properties]}
    transforms =
      for prop <- properties, name <- [:compact, :unfold, :get_keys, :to_map],
          do: {name, [prop]}
    rules = [
      a: :b,
      b: :c,
      c: 1
    ]
    substitutions =
      for prop <- properties, name <- [:substitute_aliases, :substitute_negations],
          do: {name, [rules, prop]}
    expansions = [
      [{:a, [:b, :c]}, {:b, [42]}],
      [{{:a, false}, [:x]}, {:a, [:y]}],
      [{:a, [:other]}, {{:a, true}, [:same_key]}]
    ]
    expansion_calls = for prop <- properties, expansion <- expansions,
      do: {:expand, [expansion, prop]}
    stages = [{:negations, [{false, true}]}, {:aliases, rules}, {:expand, hd(expansions)}]
    workflows = for prop <- properties, name <- [:normalize, :to_map],
      do: {name, [prop, stages]}
    grouping = for prop <- properties, do: {:split, [prop, [:a, :a, 1, 1.0]]}
    specific = [
      {:property, [{:a, true}]},
      {:property, [1, true]},
      {:get_value, [:missing, [], :default_value]},
      {:from_map, [%{:a => true, :b => 1, 1 => 1, 1.0 => :distinct}]}
    ]
    calls = specific ++ exact_queries ++ transforms ++ substitutions ++ expansion_calls ++ workflows ++ grouping
    Enum.map(calls, &compare_unordered_keys/1)
  end

  # get_keys/1 explicitly leaves the order unspecified. Set equality
  # preserves exact keys, including the distinction between 1 and 1.0.
  defp compare_unordered_keys({:get_keys, args}) do
    {:get_keys, args, %{
      setup: fn -> :ok end,
      observe: fn -> :ok end,
      normalize: fn {{:ok, keys}, :ok} -> {{:ok, MapSet.new(keys)}, :ok} end
    }}
  end
  defp compare_unordered_keys(call), do: call
end
