# Calls for checking ExNative's Keyword against Elixir's (differential.exs).
defmodule StdlibCalls.Keyword do
  # Keyword: generated keyword lists with repeated keys, malformed lists, and
  # a non-atom key, through every public function.
  def calls do
    samples = for seed <- 1..120, do: keyword(seed)
    odd = [[], [:a], [{"a", 1}], [{:a, 1}, {:b, 2}, :x], [{:a, 1} | :tail], [{:a, 1, 2}], [a: 1, a: 1.0], [a: 1.0, a: 1]]
    keys = [:a, :b, :c, :d, :z, "a"]

    others = Enum.take(samples, 8) ++ odd

    general =
      Stream.flat_map(samples ++ odd, fn kw ->
        for other <- others, key <- keys, call <- keyword_calls(kw, other, key), do: call
      end)

    # Specs with repeated keys, defaults and the odd malformed entry decide
    # which entry each key uses and the order of the defaults.
    validation =
      for kw <- samples ++ odd, spec <- Enum.map(1..80, &spec/1), name <- [:validate, :validate!],
          do: {name, [kw, spec]}

    Stream.concat(general, validation)
  end

  defp spec(seed) do
    :rand.seed(:exsss, {seed, seed * 3 + 5, seed * 11 + 7})

    for _ <- List.duplicate(nil, :rand.uniform(7) - 1) do
      key = Enum.random([:a, :b, :c, :d])

      case :rand.uniform(20) do
        n when n <= 9 -> key
        n when n <= 18 -> {key, n}
        19 -> {key, 1, 2}
        20 -> "bad"
      end
    end
  end

  defp keyword(seed) do
    :rand.seed(:exsss, {seed, seed * 7 + 1, seed * 13 + 2})
    for _ <- List.duplicate(nil, :rand.uniform(7) - 1), do: {Enum.random([:a, :b, :c, :d]), :rand.uniform(9)}
  end

  defp keyword_calls(kw, other, key) do
    even = fn {_key, value} -> rem(value, 2) == 0 end
    triple = fn key, value1, value2 -> {key, value1, value2} end
    pair = fn value -> {value, :updated} end

    [
      {:delete, [kw, key]}, {:delete, [kw, key, 1]}, {:delete_first, [kw, key]}, {:drop, [kw, [key, :b]]},
      {:equal?, [kw, other]}, {:fetch, [kw, key]}, {:fetch!, [kw, key]}, {:filter, [kw, even]},
      {:from_keys, [[key, :b], 0]}, {:get, [kw, key]}, {:get, [kw, key, :d]},
      {:get_and_update, [kw, key, fn value -> {value, :new} end]}, {:get_and_update, [kw, key, fn _ -> :pop end]},
      {:get_and_update, [kw, key, fn _ -> :bad end]}, {:get_and_update!, [kw, key, fn value -> {value, :new} end]},
      {:get_and_update!, [kw, key, fn _ -> :pop end]}, {:get_lazy, [kw, key, fn -> :lazy end]},
      {:get_values, [kw, key]}, {:has_key?, [kw, key]}, {:intersect, [kw, other]}, {:intersect, [kw, other, triple]},
      {:keys, [kw]}, {:keyword?, [kw]}, {:map, [kw, fn {key, value} -> {key, value} end]}, {:merge, [kw, other]},
      {:merge, [kw, other, triple]}, {:new, []}, {:new, [kw]}, {:new, [kw, fn item -> item end]}, {:pop, [kw, key]},
      {:pop, [kw, key, :d]}, {:pop!, [kw, key]}, {:pop_first, [kw, key]}, {:pop_first, [kw, key, :d]},
      {:pop_lazy, [kw, key, fn -> :lazy end]}, {:pop_values, [kw, key]}, {:put, [kw, key, 0]},
      {:put_new, [kw, key, 0]}, {:put_new_lazy, [kw, key, fn -> 0 end]}, {:reject, [kw, even]},
      {:replace, [kw, key, 0]}, {:replace!, [kw, key, 0]}, {:replace_lazy, [kw, key, pair]},
      {:size, [kw]}, {:split, [kw, [key, :c]]}, {:split_with, [kw, even]}, {:take, [kw, [key, :c]]},
      {:to_list, [kw]}, {:update, [kw, key, :d, pair]}, {:update!, [kw, key, pair]},
      {:validate, [kw, [:a, :b, {:c, 3}]]}, {:validate!, [kw, [:a, :b, {:c, 3}]]},
      {:validate, [kw, [:a, "bad", {:d, 4}]]}, {:validate!, [kw, [:a, {:d, 4}, 3]]}, {:validate!, [kw, [:a, {}, {:b, 1, 2}]]},
      {:validate!, [kw, [{:b, 1, 2}, :a]]}, {:validate, [kw, [:b, :b, {:a, 1}, {:a, 2}, {:c}]]},
      {:validate, [kw, [{:b, 4}, :b, {"c", 1}, :d, :a]]}, {:validate!, [kw, [:a, :b, :c, :d, {:a, 9}, {:d, 9}]]},
      {:values, [kw]}
    ]
  end
end
