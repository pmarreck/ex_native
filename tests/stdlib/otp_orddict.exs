# Usage: elixir otp_orddict.exs CANDIDATE OTP_TEST_DIR original|candidate|control
# Compile the upstream suite in the oracle process and retarget its orddict
# references. The suite does not become native application input.
defmodule OtpOrddictSuite do
  def run(source, upstream, mode) do
    target = load_candidate(source, mode)
    :dict_test_lib = compile(Path.join(upstream, "dict_test_lib.erl"), target)
    suite = compile(Path.join(upstream, "dict_SUITE.erl"), target)

    case mode do
      "control" ->
        {:error, {:badmatch, 1}} = run_case(suite, :create)
        IO.puts("dict_SUITE rejected the size control")
      _ ->
        cases = suite.all()
        true = cases != []
        for name <- cases do
          :ok = run_case(suite, name)
          IO.puts("passed dict_SUITE.#{name}/1")
        end
        IO.puts("passed dict_SUITE (#{length(cases)} upstream behavior cases)")
    end
  end

  defp load_candidate(_source, "original"), do: :orddict
  defp load_candidate(source, mode) do
    text = File.read!(source)
    text = if mode == "control" do
      from = "def size(dictionary), do: length(dictionary)"
      true = String.contains?(text, from)
      String.replace(text, from, "def size(dictionary), do: length(dictionary) + 1", global: false)
    else
      text
    end
    [{module, _binary}] = Code.compile_string(text, source)
    module
  end

  defp compile(path, target) do
    {:ok, forms} = :epp.parse_file(String.to_charlist(path), [])
    mapped = Enum.map(forms, &retarget(&1, target))
    {:ok, module, binary} = :compile.forms(mapped, [:binary, :return_errors])
    {:module, ^module} = :code.load_binary(module, String.to_charlist(path), binary)
    module
  end

  defp retarget({:attribute, line, :module, :dict_SUITE}, _),
    do: {:attribute, line, :module, :exnative_orddict_suite}
  defp retarget({:atom, line, :orddict}, target), do: {:atom, line, target}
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
      {:DOWN, ^ref, :process, ^pid, {reason, _frames}} -> {:error, reason}
      {:DOWN, ^ref, :process, ^pid, reason} -> {:error, reason}
    after
      300_000 ->
        Process.exit(pid, :kill)
        {:error, :timetrap}
    end
  end

end

[source, upstream, mode] = System.argv()
true = mode in ["original", "candidate", "control"]
OtpOrddictSuite.run(source, upstream, mode)
