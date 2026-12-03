# Usage: elixir otp_base64.exs CANDIDATE BASE64_SUITE_ERL original|candidate
defmodule :exnative_bif do
  def argument_error(""), do: :erlang.error(:badarg)
end

defmodule OtpBase64Suite do
  def run(source, suite_path, mode) do
    target = case mode do
      "original" -> :base64
      "candidate" ->
        [{module, _binary}] = Code.compile_file(source)
        module
    end
    {:ok, forms} = :epp.parse_file(String.to_charlist(suite_path), [])
    {:ok, suite, binary} = :compile.forms(Enum.map(forms, &retarget(&1, target)), [:binary, :return_errors])
    {:module, ^suite} = :code.load_binary(suite, String.to_charlist(suite_path), binary)

    tests = Enum.flat_map(suite.all(), fn
      {:group, group} ->
        {^group, _options, group_cases} = Enum.find(suite.groups(), &(elem(&1, 0) == group))
        Enum.map(group_cases, &{&1, 600_000})
      testcase -> [{testcase, 240_000}]
    end)
    true = tests != []
    failures = for {testcase, timetrap} <- tests, reduce: [] do
      failures ->
        case run_case(suite, testcase, timetrap) do
          :ok ->
            IO.puts("passed base64_SUITE.#{testcase}/1")
            failures
          {:error, reason} ->
            IO.inspect(reason, label: "failed base64_SUITE.#{testcase}/1", limit: 6)
            [testcase | failures]
        end
    end
    IO.puts("base64_SUITE: #{length(tests)} cases, #{length(failures)} failures")
    if failures != [], do: System.halt(1)
  end

  defp retarget({:attribute, line, :module, :base64_SUITE}, _),
    do: {:attribute, line, :module, :exnative_base64_suite}
  defp retarget({:atom, line, :base64}, target), do: {:atom, line, target}
  defp retarget(tuple, target) when is_tuple(tuple),
    do: tuple |> Tuple.to_list() |> Enum.map(&retarget(&1, target)) |> List.to_tuple()
  defp retarget(list, target) when is_list(list), do: Enum.map(list, &retarget(&1, target))
  defp retarget(value, _target), do: value

  defp run_case(suite, name, timetrap) do
    {pid, ref} = spawn_monitor(fn ->
      :rand.seed(:exsplus, {1, 2, 42})
      apply(suite, name, [[]])
      exit(:passed)
    end)
    receive do
      {:DOWN, ^ref, :process, ^pid, :passed} -> :ok
      {:DOWN, ^ref, :process, ^pid, reason} -> {:error, reason}
    after
      timetrap ->
        Process.exit(pid, :kill)
        {:error, :timetrap}
    end
  end
end

[source, suite, mode] = System.argv()
OtpBase64Suite.run(source, suite, mode)
