# Run the pinned OTP sets_SUITE against ExNative's module on BEAM. The suite
# and its docs stay in the oracle and never become application input.
defmodule OtpOrdsetsSuite do
  def run(source, upstream, mode) do
    module = load_candidate(source, mode)
    {:ok, :sets_test_lib} = compile(Path.join(upstream, "sets_test_lib.erl"), & &1)
    suite_path = Path.join(upstream, "sets_SUITE.erl")
    {:ok, suite} = compile(suite_path, &retarget(&1, module))

    names = suite.all() -- [
      :take_smallest, :take_largest, :iterate,
      :doctests_gb_sets, :doctests_ordsets, :doctests_sets
    ]

    if mode == "control" do
      {:error, {:error, {:badmatch, 1}, _frames}} = run_case(suite, :create)
      IO.puts("sets_SUITE rejected the size control")
    else
      for name <- names do
        :ok = run_case(suite, name)
        IO.puts("passed sets_SUITE.#{name}/1")
      end
      run_doctests(module)
      IO.puts("passed sets_SUITE.doctests_ordsets/1 (#{length(names)} behavior cases)")
    end
  end

  defp load_candidate(_source, "original"), do: :ordsets
  defp load_candidate(source, mode) do
    text = File.read!(source)
    text = if mode == "control" do
      from = "def size(set), do: length(set)"
      true = String.contains?(text, from)
      String.replace(text, from, "def size(set), do: length(set) + 1", global: false)
    else
      text
    end

    [{module, _binary}] = Code.compile_string(text, source)
    module
  end

  defp compile(path, mapper) do
    {:ok, forms} = :epp.parse_file(String.to_charlist(path), [])
    {:ok, module, binary} = :compile.forms(Enum.map(forms, mapper), [:binary, :return_errors])
    {:module, ^module} = :code.load_binary(module, String.to_charlist(path), binary)
    {:ok, module}
  end

  defp retarget({:attribute, line, :module, :sets_SUITE}, _),
    do: {:attribute, line, :module, :exnative_ordsets_suite}
  defp retarget({:atom, line, :ordsets}, module), do: {:atom, line, module}
  defp retarget(tuple, module) when is_tuple(tuple),
    do: tuple |> Tuple.to_list() |> Enum.map(&retarget(&1, module)) |> List.to_tuple()
  defp retarget(list, module) when is_list(list), do: Enum.map(list, &retarget(&1, module))
  defp retarget(value, _module), do: value

  defp run_case(suite, name) do
    {pid, ref} = spawn_monitor(fn ->
      :rand.seed(:exsplus, {1, 2, 42})
      result = try do
        apply(suite, name, [[]])
        :ok
      catch
        kind, reason -> {:error, {kind, reason, __STACKTRACE__}}
      end
      exit({:result, result})
    end)

    receive do
      {:DOWN, ^ref, :process, ^pid, {:result, result}} -> result
      {:DOWN, ^ref, :process, ^pid, reason} -> {:error, {:died, reason}}
    after
      300_000 ->
        Process.exit(pid, :kill)
        {:error, :timetrap}
    end
  end

  defp run_doctests(:ordsets), do: validate_docs(:shell_docs.test(:ordsets, []))

  defp run_doctests(module) do
    {:ok, {:docs_v1, anno, lang, format, module_doc, metadata, docs}} = :code.get_doc(:ordsets)
    rewritten = for {id, line, signatures, doc, meta} <- docs,
      do: {id, line, signatures, retarget_doc(doc, module), meta}
    input = {:docs_v1, anno, lang, format, retarget_doc(module_doc, module), metadata, rewritten}
    validate_docs(:shell_docs_test.module(input, []))
  end

  defp validate_docs(:ok), do: :ok
  defp validate_docs({:comment, _}), do: :ok

  defp retarget_doc(docs, module) when is_map(docs) do
    Map.new(docs, fn {language, body} ->
      {language, String.replace(body, "ordsets:", "'#{module}':")}
    end)
  end
  defp retarget_doc(doc, _module), do: doc
end

[source, upstream, mode] = System.argv()
true = mode in ["original", "candidate", "control"]
OtpOrdsetsSuite.run(source, upstream, mode)
