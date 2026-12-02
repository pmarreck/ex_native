# Usage: elixir stdlib_module_coverage.exs INVENTORY MODULE FIXTURE_MODULE REACHABILITY
# Call this after the fixture's native and BEAM output comparison succeeds.
defmodule ErlangStdlibModuleCoverage do
  def require_native_comparison(inventory, module, fixture_module, report_path) do
    ["module\tkind\tfunction\tarity\tvisibility" | entries] =
      inventory |> File.read!() |> String.split("\n", trim: true)
    entries = Enum.map(entries, fn line ->
      [name, "function", function, arity, visibility] = String.split(line, "\t")
      true = visibility in ["public", "equivalent"]
      {_arity, ""} = Integer.parse(arity)
      {name, function, arity}
    end)
    required =
      for {^module, name, arity} <- entries,
          into: MapSet.new(), do: "#{module}.#{name}/#{arity}"
    true = MapSet.size(required) > 0

    report = report_path |> File.read!() |> JSON.decode!()
    entry = Map.fetch!(report, "entry")
    prefix = fixture_module <> "."
    true = String.starts_with?(entry, prefix)
    %{} = Map.fetch!(report, "original")
    if report["original"] != %{} or report["original_macro_expansions"] != %{} or
        report["unmeasured_macro_functions"] != [] do
      raise "#{fixture_module} reaches original or unmeasured code"
    end

    paths = Map.to_list(Map.fetch!(report, "functions")) ++ Map.to_list(Map.fetch!(report, "adapters"))
    direct =
      for {name, [^entry | rest]} <- paths,
          rest != [],
          Enum.all?(Enum.drop(rest, -1), &String.starts_with?(&1, prefix)),
          label = normalize(name),
          label == normalize(List.last(rest)),
          into: MapSet.new(), do: label

    missing = required |> MapSet.difference(direct) |> Enum.sort()
    if missing != [] do
      raise "#{fixture_module} has no direct native comparison path for #{Enum.join(missing, ", ")}"
    end

    IO.puts("#{module}: #{MapSet.size(required)} public arities reached directly with clean native provenance")
  end

  defp normalize(label), do: String.replace(label, ~r/\$native\d+\//, "/")
end

[inventory, module, fixture_module, report] = System.argv()
ErlangStdlibModuleCoverage.require_native_comparison(inventory, module, fixture_module, report)
