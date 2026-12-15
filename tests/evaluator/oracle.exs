# Records the evaluator's oracle (docs/plan_context/native-evaluator.md):
# for each case, what each of its modules' run/0 returns or raises under
# pinned Elixir, `{:ok, value}` or `{:raised, class, reason}` as Erlang
# catches it, in deterministic external term format. It runs only in
# tests; nothing it produces ships.
#
#   elixir oracle.exs CASES OUT
#
# CASES is a directory of NAME.ex files, compiled each in turn; OUT gets
# NAME.etf for each, a list of {module, result} sorted by module. A case
# that does not compile, whose modules define no run/0, or whose result
# holds a function, a pid, a port or a reference, which no recording can
# hold as a value to compare, fails the recording.
defmodule EvaluatorOracle do
  def plain?(term) when is_function(term) or is_pid(term) or is_port(term) or is_reference(term),
    do: false

  def plain?(term) when is_tuple(term), do: plain?(Tuple.to_list(term))
  def plain?(term) when is_map(term), do: plain?(Map.to_list(term))
  def plain?([head | tail]), do: plain?(head) and plain?(tail)
  def plain?(_), do: true
end

[cases, out] = System.argv()
File.mkdir_p!(out)

for name <- Enum.sort(File.ls!(cases)), String.ends_with?(name, ".ex") do
  modules = Code.compile_file(Path.join(cases, name))

  results =
    for {module, _binary} <- Enum.sort(modules), function_exported?(module, :run, 0) do
      result =
        try do
          {:ok, module.run()}
        catch
          class, reason -> {:raised, class, reason}
        end

      if not EvaluatorOracle.plain?(result) do
        raise "#{name}: #{inspect(module)}.run/0 gives #{inspect(result)}, which holds a function, a pid, a port or a reference"
      end

      {module, result}
    end

  if results == [], do: raise("#{name} defines no module with run/0")
  File.write!(Path.join(out, Path.rootname(name) <> ".etf"), :erlang.term_to_binary(results, [:deterministic]))
end
