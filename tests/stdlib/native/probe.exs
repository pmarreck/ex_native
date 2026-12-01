# Runs in an isolated directory supplied by the Nix probe command. Each
# result describes this representative call and its dependencies on each target.
defmodule PendingProbe do
  def run(compiler, pending_file, calls_file) do
    {pending, _} = Code.eval_file(pending_file)
    {calls, _} = Code.eval_file(calls_file)

    if Enum.sort(Map.keys(pending)) != Enum.sort(Map.keys(calls)) do
      raise "probe calls must have exactly the same labels as pending.exs"
    end

    pending
    |> Enum.sort()
    |> Enum.with_index()
    |> Task.async_stream(
      fn {{label, previous}, index} ->
        source = "probe-#{index}.ex"
        call = Map.fetch!(calls, label)

        File.write!(source, """
        defmodule PendingProbeCase do
          def main do
            _ = #{call}
            IO.puts("compiled")
          end
        end
        """)

        targets =
          for target <- ["native", "actor"], into: %{} do
            {target, analyze(compiler, source, target, label)}
          end

        {label, %{previous_reason: previous, candidate_reason: reason(targets), targets: targets}}
      end,
      max_concurrency: 2,
      timeout: :infinity
    )
    |> Map.new(fn {:ok, result} -> result end)
    |> JSON.encode!()
    |> IO.puts()
  end

  defp reason(%{"native" => %{errors: [native | _]}, "actor" => %{errors: [actor | _]}}) do
    cond do
      native["message"] == actor["message"] -> native["message"]
      native["code"] == "EXN-TARGET" -> "actor: #{actor["message"]}"
      true -> "native: #{native["message"]}; actor: #{actor["message"]}"
    end
  end

  defp reason(_), do: nil

  defp analyze(compiler, source, target, label) do
    args = [
      "--kill-after=10s", "90s", compiler, "emit-rust", source,
      "--target", target, "--entry", "PendingProbeCase.main/0",
      "--diagnostics", "json", "--out-dir", "#{source}-#{target}"
    ]

    case System.cmd("timeout", args, stderr_to_stdout: true) do
      {_output, 0} ->
        %{outcome: "emitted Rust; add a BEAM comparison before claiming coverage"}

      {output, 1} ->
        errors =
          for line <- String.split(output, "\n", trim: true),
              diagnostic = JSON.decode!(line),
              diagnostic["severity"] == "error" do
            Map.take(diagnostic, ["code", "message"])
          end

        if errors == [], do: raise("#{label} (#{target}) exited without an error: #{output}")
        %{outcome: "rejected", errors: errors}

      {output, status} ->
        raise "#{label} (#{target}) exited with unexpected status #{status}: #{output}"
    end
  end
end

[compiler, pending, calls] = System.argv()
PendingProbe.run(compiler, pending, calls)
