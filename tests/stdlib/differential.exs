# Checks ExNative's own standard library (decision 0010,
# docs/plan_context/own-stdlib.md) against the modules it replaces, on BEAM:
#
# - API: each module of ours exports exactly the public functions of the
#   module it replaces (decision 4);
# - behavior: deterministic calls over valid and malformed input return equal
#   values, or raise the same exception module with the same message. Only a
#   FunctionClauseError's message may differ, since it names the function
#   that had no matching clause, which may be one of our helpers
#   (decision 3).
#
# Every module the standard library provides needs a call generator below,
# so a new module cannot go unchecked.
#
# Usage: elixir differential.exs FRONTEND_DIR [--control]
#
# With --control, a deliberately changed copy of our code is checked, and the
# run must report differences.
[frontend | flags] = System.argv()
control? = flags == ["--control"]

defmodule StdlibDifferential do
  # Mutations for the control run: each source change must be detected.
  @controls %{
    "keyword.ex" => {"defp truthy?(value), do: value != nil and value != false", "defp truthy?(value), do: value != nil"}
  }

  def load(frontend, control?) do
    for path <- Path.wildcard(Path.join([frontend, "stdlib", "*.ex"])) |> Enum.sort(),
        {module, _binary} <- compile(path, control?) do
      module
    end
  end

  defp compile(path, false), do: Code.compile_file(path)

  defp compile(path, true) do
    source = File.read!(path)

    case Map.fetch(@controls, Path.basename(path)) do
      {:ok, {from, to}} ->
        true = String.contains?(source, from)
        Code.compile_string(String.replace(source, from, to, global: false), path)

      :error ->
        Code.compile_file(path)
    end
  end

  def public("Elixir.ExNative.Std." <> name), do: String.to_atom("Elixir." <> name)

  def outcome(fun) do
    try do
      {:ok, fun.()}
    rescue
      error -> {:raised, error.__struct__, String.replace(Exception.message(error), "ExNative.Std.", "")}
    end
  end

  def difference?(same, same), do: false
  def difference?({:raised, FunctionClauseError, _}, {:raised, FunctionClauseError, _}), do: false
  def difference?(_ours, _theirs), do: true

  def check(ours) do
    theirs = public(Atom.to_string(ours))
    our_api = ours.__info__(:functions) |> Enum.sort()
    their_api = theirs.__info__(:functions) |> Enum.sort()
    missing = their_api -- our_api
    extra = our_api -- their_api
    IO.puts("api #{inspect(theirs)}: #{length(their_api)} functions, #{length(missing)} missing, #{length(extra)} extra")
    for {name, arity} <- missing, do: IO.puts("  missing #{name}/#{arity}")
    for {name, arity} <- extra, do: IO.puts("  extra #{name}/#{arity}")

    {calls, differences} =
      for {name, args} <- calls(theirs), reduce: {0, 0} do
        {calls, differences} ->
          mine = outcome(fn -> apply(ours, name, args) end)
          original = outcome(fn -> apply(theirs, name, args) end)

          if difference?(mine, original) do
            if differences < 20 do
              IO.puts("  #{name}#{inspect(args, limit: 6)}\n    ours:     #{inspect(mine)}\n    original: #{inspect(original)}")
            end

            {calls + 1, differences + 1}
          else
            {calls + 1, differences}
          end
      end

    IO.puts("behavior #{inspect(theirs)}: #{calls} calls, #{differences} differences")
    {length(missing) + length(extra), differences}
  end

  # Keyword: generated keyword lists with repeated keys, malformed lists, and
  # a non-atom key, through every public function.
  def calls(Keyword) do
    samples = for seed <- 1..120, do: keyword(seed)
    odd = [[], [:a], [{"a", 1}], [{:a, 1}, {:b, 2}, :x], [{:a, 1} | :tail], [{:a, 1, 2}], [a: 1, a: 1.0], [a: 1.0, a: 1]]
    keys = [:a, :b, :c, :d, :z, "a"]

    general =
      for kw <- samples ++ odd, other <- Enum.take(samples, 8) ++ odd, key <- keys, call <- keyword_calls(kw, other, key),
          do: call

    # Specs with repeated keys, defaults and the odd malformed entry decide
    # which entry each key uses and the order of the defaults.
    validation =
      for kw <- samples ++ odd, spec <- Enum.map(1..80, &spec/1), name <- [:validate, :validate!],
          do: {name, [kw, spec]}

    general ++ validation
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

modules = StdlibDifferential.load(frontend, control?)

{api, behavior} =
  for module <- modules, reduce: {0, 0} do
    {api, behavior} ->
      {missing, differences} = StdlibDifferential.check(module)
      {api + missing, behavior + differences}
  end

IO.puts("stdlib: #{length(modules)} modules, #{api} API differences, #{behavior} behavior differences")
