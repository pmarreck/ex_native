# Differential oracle for the Erlang translator. Each module is translated,
# compiled as Elixir, and called with the same arguments as the original
# OTP or fixture module; results and raised reasons must agree.
#
# Usage: elixir oracle.exs FRONTEND_DIR FIXTURE_EBIN [--control]
#
# With --control, one translated operator is deliberately changed, and the
# run must report differences.
[frontend, ebin | flags] = System.argv()
Code.require_file("erlang.exs", frontend)
Code.require_file("cases.exs", __DIR__)
true = Code.append_path(ebin)

defmodule ErlangOracle do
  @special MapSet.new(Kernel.SpecialForms.__info__(:macros), &elem(&1, 0))

  # Elixir cannot define functions named like its special forms.
  def mangle(name), do: if(MapSet.member?(@special, name), do: :"erl_#{name}", else: name)

  def translate(module, control?) do
    {:ok, beam} = File.read(:code.which(module))
    {:ok, translated} = ExNative.Frontend.Erlang.from_beam(beam)
    target = Module.concat(Translated, module)

    definitions =
      for {{name, _arity}, kind, _meta, clauses} <- translated.definitions,
          {_meta, args, guards, body} <- clauses do
        head = {mangle(name), [], args}
        head = if guards == [], do: head, else: {:when, [], [head | guards]}
        elixirize({kind, [], [head, [do: body]]}, control?)
      end

    # Natively implemented functions delegate to the BEAM implementation.
    natives =
      for {name, arity} <- translated.natives do
        args = Macro.generate_arguments(arity, __MODULE__)
        {:def, [], [{mangle(name), [], args}, [do: {{:., [], [module, name]}, [], args}]]}
      end

    kernel = Kernel.__info__(:functions) ++ Kernel.__info__(:macros)
    names = for({{name, arity}, _, _, _} <- translated.definitions, do: {name, arity}) ++ translated.natives
    excluded = for {name, arity} <- names, {mangle(name), arity} in kernel, do: {mangle(name), arity}
    body = [{:import, [], [Kernel, [except: excluded]]} | definitions ++ natives]
    quoted = {:defmodule, [], [target, [do: {:__block__, [], body}]]}

    {result, diagnostics} =
      Code.with_diagnostics(fn ->
        try do
          Code.compile_quoted(quoted, "translated_#{module}.ex")
        rescue
          error -> {:error, Exception.message(error)}
        end
      end)

    case result do
      [{^target, _}] ->
        {:ok, target, length(translated.definitions)}

      {:error, message} ->
        details = for %{severity: :error} = d <- diagnostics, do: d.message
        {:error, Enum.join([message | details], "; ")}
    end
  end

  defp elixirize(ast, control?) do
    Macro.prewalk(ast, fn
      # Erlang's short-circuit operators are Elixir's and/or.
      {{:., _, [:erlang, :andalso]}, meta, [a, b]} -> {:and, meta, [a, b]}
      {{:., _, [:erlang, :orelse]}, meta, [a, b]} -> {:or, meta, [a, b]}
      {{:., m, [:erlang, :+]}, meta, args} when control? -> {{:., m, [:erlang, :-]}, meta, args}
      {name, meta, args} = node when is_atom(name) and is_list(meta) and is_list(args) ->
        if meta[:erlang_local], do: {mangle(name), meta, args}, else: node
      {:&, m1, [{:/, m2, [{name, m3, nil}, arity]}]} when is_atom(name) ->
        {:&, m1, [{:/, m2, [{mangle(name), m3, nil}, arity]}]}
      other -> other
    end)
  end

  # Each call runs in its own process so mailbox fixtures stay isolated. A
  # call that never returns is reported instead of awaited forever.
  def outcome(fun) do
    task =
      Task.async(fn ->
        try do
          {:ok, fun.()}
        catch
          class, reason -> {class, reason}
        end
      end)

    case Task.yield(task, 60_000) || Task.shutdown(task, :brutal_kill) do
      {:ok, result} -> result
      nil -> :no_result_within_60_seconds
    end
  end

  # Returns the differences and how many original calls returned normally.
  def compare(module, target, calls) do
    Enum.reduce(calls, {[], 0}, fn {name, args}, {differences, returned} ->
      expected = outcome(fn -> apply(module, name, args) end)
      actual = outcome(fn -> apply(target, mangle(name), args) end)
      returned = if match?({:ok, _}, expected), do: returned + 1, else: returned
      if expected == actual, do: {differences, returned}, else: {[{name, args, expected, actual} | differences], returned}
    end)
    |> then(fn {differences, returned} -> {Enum.reverse(differences), returned} end)
  end
end

control? = "--control" in flags
modules = if control?, do: [{:translation_basics, ErlangTranslationCases.calls()[:translation_basics]}], else: ErlangTranslationCases.calls()
# Signature inference over large translated modules exhausts memory, and
# the oracle compares behavior, not inferred types.
Code.put_compiler_option(:infer_signatures, false)
Code.put_compiler_option(:ignore_module_conflict, true)

totals =
  Enum.reduce(modules, %{modules: 0, calls: 0, differences: 0, failures: 0}, fn {module, calls}, totals ->
    case ErlangOracle.translate(module, control?) do
      {:ok, target, count} ->
        {differences, returned} = ErlangOracle.compare(module, target, calls)
        IO.puts("module #{module}: #{count} definitions, #{length(calls)} calls, #{returned} returned, #{length(differences)} differences")

        for {name, args, expected, actual} <- Enum.take(differences, 5) do
          IO.puts("  #{name}#{inspect(args, limit: 6)}: expected #{inspect(expected, limit: 8)}, got #{inspect(actual, limit: 8)}")
        end

        %{totals | modules: totals.modules + 1, calls: totals.calls + length(calls), differences: totals.differences + length(differences)}

      {:error, message} ->
        IO.puts("module #{module}: translation failed: #{String.slice(message, 0, 400)}")
        %{totals | modules: totals.modules + 1, failures: totals.failures + 1}
    end
  end)

IO.puts("total: #{totals.modules} modules, #{totals.calls} calls, #{totals.differences} differences, #{totals.failures} failures")
