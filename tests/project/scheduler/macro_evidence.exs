# The macro evidence of the frontend's build in the project scheduler
# oracle (oracle.sh, compile.exs): the frontend attributes the macro calls
# Elixir's compiler traced to the definitions as written, from the default
# arguments of each file's tree, which the scheduler's worker records as it
# parses the file (OriginalMacroEvidence.parsed/2, read by from_project/4).
# Before, the frontend parsed each file again for this with Elixir's
# parser, which is the oracle here: for every beam the build wrote whose
# module the captured compile traced, the evidence from the recorded
# defaults must equal the evidence from that parse.
defmodule SchedulerOracle.MacroEvidence do
  alias ExNative.Frontend.OriginalMacroEvidence

  # Returns {modules compared, modules measured}.
  def check(trace, build) do
    results =
      for path <- Path.wildcard(Path.join(build, "**/*.beam")),
          beam = File.read!(path),
          {:ok, module, file} <- [elixir_source(beam)],
          Map.has_key?(trace, module) do
        recorded = OriginalMacroEvidence.from_project(trace, module, beam, file)
        reparsed = reparsed(trace, module, beam, file)

        if recorded != reparsed do
          raise "the macro evidence of #{inspect(module)} (#{file}) from the scheduler's parse, " <>
                  "#{inspect(recorded, limit: 20)}, is not the evidence from Elixir's parse, " <>
                  inspect(reparsed, limit: 20)
        end

        recorded
      end

    {length(results), Enum.count(results, &match?({:ok, _, _}, &1))}
  end

  # The frontend's evidence before it read the recorded defaults: the
  # file parsed again, by Elixir's parser, with columns and token metadata.
  defp reparsed(trace, module, beam, file) do
    with {:ok, source} <- File.read(file),
         {:ok, ast} <-
           Code.string_to_quoted(source, columns: true, token_metadata: true, emit_warnings: false) do
      OriginalMacroEvidence.definitions(trace, module, beam, ast, file)
    else
      _ -> :unmeasured
    end
  end

  defp elixir_source(beam) do
    with {:ok, {module, [debug_info: {:debug_info_v1, backend, data}]}} <-
           :beam_lib.chunks(beam, [:debug_info]),
         {:ok, %{file: file}} <- backend.debug_info(:elixir_v1, module, data, []) do
      {:ok, module, file}
    else
      _ -> :error
    end
  end
end
