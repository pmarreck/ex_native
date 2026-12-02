# Usage: elixir stdlib_coverage.exs INVENTORY SURVEY MANIFEST PROBE NATIVE_REPORT...
# INVENTORY is the public-functions.tsv from stdlib_inventory.exs. SURVEY
# is the per-function compiler survey. PROBE is the mixed historical
# Erlang native oracle's reachability report. Pass independent reports
# from successful native/BEAM comparisons as NATIVE_REPORT.
defmodule ErlangStdlibCoverage do
  def run(inventory, survey_path, manifest_path, probe_path, report_paths) do
    true = report_paths != []
    reports = Enum.map(report_paths, &read_report/1)
    probe = read_report(probe_path)
    originals = original_labels(probe)

    evidence =
      for report <- reports,
          {source, report_key} <- [implementation: "functions", adapter: "adapters"],
          status = provenance(report),
          status != :unqualified,
          reduce: %{} do
        found ->
          Enum.reduce(Map.keys(Map.fetch!(report, report_key)), found, fn label, evidence ->
            key = {normalize(label), source}
            Map.update(evidence, key, status, &stronger(&1, status))
          end)
      end

    survey = Map.new(lines(survey_path), fn line ->
      [entry, result, _details] = String.split(line, "\t", parts: 3)
      {entry, result}
    end)
    manifest = manifest_path |> lines() |> Enum.reject(&String.starts_with?(&1, "#")) |> MapSet.new()
    [_header | functions] = lines(inventory)
    true = functions != []

    header = ~w(module function arity native_survey translated_oracle independent_implementation independent_adapter)
    IO.puts(Enum.join(header, "\t"))
    for line <- functions do
      [module, "function", name, arity, _doc] = String.split(line, "\t")
      id = Enum.join([module, name, arity], "__")
      label = "#{module}.#{name}/#{arity}"
      compilation = Map.get(survey, id, :unsurveyed)
      comparison = comparison(id, label, manifest, originals)
      implementation = Map.get(evidence, {label, :implementation}, :unestablished)
      adapter = Map.get(evidence, {label, :adapter}, :unestablished)
      IO.puts(Enum.join([module, name, arity, compilation, comparison, implementation, adapter], "\t"))
    end
  end

  defp comparison(id, label, manifest, originals) do
    cond do
      not MapSet.member?(manifest, id) -> :uncompared
      MapSet.member?(originals, label) -> :translated_definition
      true -> :compared_in_mixed_program
    end
  end

  defp provenance(report) do
    cond do
      map_size(Map.fetch!(report, "original")) > 0 -> :unqualified
      Map.fetch!(report, "unmeasured_macro_functions") != [] -> :unqualified
      map_size(Map.fetch!(report, "original_macro_expansions")) > 0 -> :counted_macros_report
      true -> :clean_report
    end
  end

  defp stronger(:clean_report, _), do: :clean_report
  defp stronger(_, :clean_report), do: :clean_report
  defp stronger(:counted_macros_report, :counted_macros_report), do: :counted_macros_report

  defp original_labels(report) do
    report |> Map.fetch!("original") |> Map.values() |> Enum.concat() |> MapSet.new(&normalize/1)
  end

  defp normalize(label), do: String.replace(label, ~r/\$native\d+\//, "/")
  defp lines(path), do: path |> File.read!() |> String.split("\n", trim: true)
  defp read_report(path), do: path |> File.read!() |> JSON.decode!()
end

[inventory, survey, manifest, probe | reports] = System.argv()
ErlangStdlibCoverage.run(inventory, survey, manifest, probe, reports)
