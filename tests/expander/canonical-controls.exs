# Controls for ExpansionOracle.canonical/1 (oracle.exs), run by the
# expanderOracle check. It must put the clauses of a definition that runs
# the same in any clause order in the order of their arguments, and keep
# Elixir's order for one with a guard, a variable or a repeated literal,
# whose order may change what runs.
#
# Usage: elixir canonical-controls.exs ORACLE
[oracle] = System.argv()

# The oracle's module alone, without running any of its modes.
[module_source | _] = oracle |> File.read!() |> String.split("\ncase System.argv() do")
Code.eval_string(module_source)

canonical = fn clauses ->
  {:elixir_v1, info, []} =
    ExpansionOracle.canonical({:elixir_v1, %{definitions: [{{:f, 1}, :def, [], clauses}]}, []})

  [{{:f, 1}, :def, [], result}] = info.definitions
  result
end

clause = fn args, guards -> {[line: 1], args, guards, :body} end
variable = {:x, [], nil}

sorted = canonical.([clause.([:b], []), clause.(["a"], []), clause.([1], [])])

if Enum.map(sorted, &elem(&1, 1)) != [[1], [:b], ["a"]],
  do: raise("disjoint literal clauses were not put in the order of their arguments")

for {why, clauses} <- [
      {"a guard", [clause.([:b], [true]), clause.([:a], [])]},
      {"a variable", [clause.([variable], []), clause.([:a], [])]},
      {"a repeated literal", [clause.([:b], []), clause.([:a], []), clause.([:b], [])]}
    ] do
  if canonical.(clauses) != clauses, do: raise("clauses with #{why} were reordered")
end

IO.puts("canonical order controls pass")
