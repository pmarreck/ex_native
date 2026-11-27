# Differential check of the Erlang definitions that replace built-in
# functions: each shim must return what the BIF returns, or raise the
# ArgumentError message Elixir reports for it.
#
# Usage: elixir shims.exs FRONTEND_DIR [--control]
#
# With --control, the key comparison is changed from == to =:=, and the run
# must report differences.
[frontend | flags] = System.argv()

defmodule :exnative_bif do
  # The native intrinsic raises badarg reported with these argument lines.
  def argument_error(""), do: raise(ArgumentError, "argument error")
  def argument_error(details), do: raise(ArgumentError, "errors were found at the given arguments:\n\n" <> details)
end

defmodule ShimOracle do
  def load(path, module, control?) do
    {:ok, forms} = :epp.parse_file(String.to_charlist(path), [])

    forms =
      Enum.map(forms, fn
        {:attribute, line, :module, _} -> {:attribute, line, :module, module}
        form when control? -> mutate(form)
        form -> form
      end)

    {:ok, ^module, binary} = :compile.forms(forms, [:binary, :return_errors])
    {:module, ^module} = :code.load_binary(module, ~c"shim", binary)
  end

  defp mutate({:op, line, :==, left, right}), do: {:op, line, :"=:=", mutate(left), mutate(right)}
  defp mutate(tuple) when is_tuple(tuple), do: tuple |> Tuple.to_list() |> Enum.map(&mutate/1) |> List.to_tuple()
  defp mutate(list) when is_list(list), do: Enum.map(list, &mutate/1)
  defp mutate(other), do: other

  def outcome(fun) do
    {:ok, fun.()}
  rescue
    error -> {:raise, error.__struct__, Exception.message(error)}
  end
end

control? = "--control" in flags
ShimOracle.load(Path.join([frontend, "bif", "lists.erl"]), :exnative_shim_lists, control?)
:rand.seed(:exsss, {7, 11, 13})

keys = [:a, :b, 1, 1.0, 2, "a", {:a}, []]
positions = [1, 2, 3, 0, -1, :x, 1.0, 2 ** 60, 2 ** 70]
element = fn -> Enum.random([{:a}, {:a, 1}, {:b, 2}, {1.0, :x}, {1, :y}, :a, 1, {}, {:a, :b, :c}, [:a]]) end
random_list = fn -> for _ <- 0..:rand.uniform(5), do: element.() end
lists = [[], [{:a}], [{:a, 1}, {:b, 2}], [{1.0, :x}], [{:a} | :tail], [{:z} | :tail], :not_a_list, "abc", [1 | 2]] ++
  for(_ <- 1..12, do: random_list.())

calls =
  for(key <- keys, n <- positions, list <- lists, name <- [:keymember, :keyfind, :keysearch], do: {name, [key, n, list]}) ++
    for(value <- [1, 1.0, :a, {:a}, 3], list <- lists, do: {:member, [value, list]}) ++
    for(list <- lists, tail <- [[], [:t], :tail], do: {:reverse, [list, tail]})

differences =
  for {name, args} <- calls,
      expected = ShimOracle.outcome(fn -> apply(:lists, name, args) end),
      actual = ShimOracle.outcome(fn -> apply(:exnative_shim_lists, name, args) end),
      expected != actual,
      do: {name, args, expected, actual}

for {name, args, expected, actual} <- Enum.take(differences, 5) do
  IO.puts("  #{name}#{inspect(args, limit: 6)}: expected #{inspect(expected)}, got #{inspect(actual)}")
end

IO.puts("shims: #{length(calls)} calls, #{length(differences)} differences")
