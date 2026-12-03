# Usage: elixir otp_proplists.exs CANDIDATE PROPLISTS_SUITE_ERL original|candidate

defmodule OtpProplistsSuite do
  def run(source, suite_path, mode) do
    module = load_candidate(source, mode)
    {:ok, forms} = :epp.parse_file(String.to_charlist(suite_path), [])
    rewritten = Enum.map(forms, &retarget(&1, module))
    {:ok, suite, binary} = :compile.forms(rewritten, [:binary, :return_errors])
    {:module, ^suite} = :code.load_binary(suite, String.to_charlist(suite_path), binary)

    tests = suite.all()
    true = tests != []
    for testcase <- tests do
      :ok = run_case(suite, testcase)
      IO.puts("passed proplists_SUITE.#{testcase}/1")
    end
    IO.puts("passed proplists_SUITE (#{length(tests)} pinned cases)")
  end

  defp load_candidate(_source, "original"), do: :proplists
  defp load_candidate(source, "candidate") do
    [{module, _binary}] = Code.compile_file(source)
    module
  end

  defp retarget({:attribute, line, :module, :proplists_SUITE}, _),
    do: {:attribute, line, :module, :exnative_queue_suite}
  defp retarget({:atom, line, :proplists}, target), do: {:atom, line, target}
  defp retarget(tuple, target) when is_tuple(tuple),
    do: tuple |> Tuple.to_list() |> Enum.map(&retarget(&1, target)) |> List.to_tuple()
  defp retarget(list, target) when is_list(list), do: Enum.map(list, &retarget(&1, target))
  defp retarget(value, _target), do: value

  defp run_case(suite, name) do
    {pid, ref} = spawn_monitor(fn ->
      :rand.seed(:exsplus, {1, 2, 42})
      apply(suite, name, [[]])
      exit(:passed)
    end)
    receive do
      {:DOWN, ^ref, :process, ^pid, :passed} -> :ok
      {:DOWN, ^ref, :process, ^pid, reason} -> {:error, reason}
    after
      240_000 ->
        Process.exit(pid, :kill)
        {:error, :timetrap}
    end
  end
end

[source, suite, mode] = System.argv()
true = mode in ["original", "candidate"]
OtpProplistsSuite.run(source, suite, mode)
