# Calls for checking ExNative's Map against Elixir's (differential.exs).
defmodule StdlibCalls.Map do
  # Map: generated maps of up to 40 entries, so both of BEAM's map layouts
  # occur, with atom, integer, float, binary and tuple keys, where 1 and 1.0
  # are different keys; a struct; values that are not maps; and key lists
  # that are improper or another enumerable, through every public function.
  def calls do
    samples = for seed <- 1..90, do: map(seed)
    odd = [%{}, %{1 => :int, 1.0 => :float}, %URI{host: "h"}, :x, [a: 1], nil, 7]
    keys = [:a, :b, 1, 1.0, "a", {1, :a}, :missing]
    others = Enum.take(samples, 6) ++ odd

    general =
      Stream.flat_map(samples ++ odd, fn map ->
        for other <- others, key <- keys, call <- map_calls(map, other, key), do: call
      end)

    construction =
      for pairs <- [[], [a: 1, b: 2, a: 3], [{1, :x}, {1.0, :y}], [1], [{:a, 1} | :tail], %{a: 1}, %URI{},
                    1..4, :x, MapSet.new([{:a, 1}])],
          call <- [{:new, [pairs]}, {:new, [pairs, fn item -> item end]}, {:new, [pairs, fn item -> {item, :v} end]},
                   {:new, [pairs, fn _item -> :bad end]}],
          do: call

    from =
      for keys <- [[], [:a, :b, :a], [1, 1.0], :x, [:a | :b]], value <- [0, nil],
          do: {:from_keys, [keys, value]}

    structs = [{:from_struct, [%URI{host: "h"}]}, {:from_struct, [%{a: 1}]}, {:from_struct, [:x]}, {:new, []}]

    Stream.concat([general, construction, from, structs])
  end

  defp map(seed) do
    :rand.seed(:exsss, {seed, seed * 5 + 3, seed * 17 + 1})
    size = Enum.random([0, 1, 2, 3, 5, 8, 31, 32, 33, 40])
    for _ <- List.duplicate(nil, size), into: %{}, do: {key(), :rand.uniform(9)}
  end

  defp key do
    case :rand.uniform(6) do
      1 -> Enum.random([:a, :b, :c, :d])
      2 -> :rand.uniform(50)
      3 -> Enum.random([1.0, 2.0, 2.5])
      4 -> Enum.random(["a", "b", "zz"])
      5 -> {Enum.random([1, 2]), Enum.random([:a, :b])}
      6 -> Enum.random([1, :a, "a"])
    end
  end

  defp map_calls(map, other, key) do
    even = fn {_key, value} -> is_integer(value) and rem(value, 2) == 0 end
    triple = fn key, value1, value2 -> {key, value1, value2} end
    pair = fn value -> {value, :updated} end

    [
      {:delete, [map, key]}, {:drop, [map, [key, :b]]}, {:drop, [map, [key, key]]}, {:drop, [map, [key | :b]]},
      {:drop, [map, [key]]}, {:drop, [map, key]}, {:equal?, [map, other]}, {:fetch, [map, key]},
      {:fetch!, [map, key]}, {:filter, [map, even]}, {:get, [map, key]}, {:get, [map, key, :d]},
      {:get_and_update, [map, key, fn value -> {value, :new} end]}, {:get_and_update, [map, key, fn _ -> :pop end]},
      {:get_and_update, [map, key, fn _ -> :bad end]}, {:get_and_update!, [map, key, fn value -> {value, :new} end]},
      {:get_and_update!, [map, key, fn _ -> :pop end]}, {:get_and_update!, [map, key, fn _ -> :bad end]},
      {:get_lazy, [map, key, fn -> :lazy end]}, {:has_key?, [map, key]}, {:intersect, [map, other]},
      {:intersect, [other, map]}, {:intersect, [map, other, triple]}, {:keys, [map]}, {:merge, [map, other]},
      {:merge, [other, map]}, {:merge, [map, other, triple]}, {:merge, [other, map, triple]}, {:pop, [map, key]},
      {:pop, [map, key, :d]}, {:pop!, [map, key]}, {:pop_lazy, [map, key, fn -> :lazy end]}, {:put, [map, key, 0]},
      {:put_new, [map, key, 0]}, {:put_new_lazy, [map, key, fn -> 0 end]}, {:reject, [map, even]},
      {:replace, [map, key, 0]}, {:replace!, [map, key, 0]}, {:replace_lazy, [map, key, pair]},
      {:split, [map, [key, :c]]}, {:split, [map, [key, key, 1]]}, {:split_with, [map, even]},
      {:take, [map, [key, :c]]}, {:take, [map, [key, key, 1.0]]}, {:take, [map, [key | :c]]}, {:to_list, [map]},
      {:update, [map, key, :d, pair]}, {:update!, [map, key, pair]}, {:values, [map]}
    ]
  end
end
