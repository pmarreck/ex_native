Code.require_file("default_macro_origins.exs", __DIR__)

defmodule ExNative.Frontend.OriginalMacroEvidence do
  @moduledoc false
  alias ExNative.Frontend.DefaultMacroOrigins

  @state {__MODULE__, :state}
  @standard_applications [:elixir, :eex, :ex_unit, :iex, :logger, :mix]

  def capture(compile) do
    table = :ets.new(__MODULE__, [:public, :set, write_concurrency: true])
    previous = Code.get_compiler_option(:tracers)
    previous_state = :persistent_term.get(@state, nil)
    :persistent_term.put(@state, {table, standard_modules()})
    Code.put_compiler_option(:tracers, Enum.uniq([__MODULE__ | previous]))

    try do
      value = compile.()
      evidence = index_by_module(:ets.tab2list(table))
      {value, evidence}
    after
      Code.put_compiler_option(:tracers, previous)
      restore(previous_state)
      :ets.delete(table)
    end
  end

  defp standard_modules do
    for app <- @standard_applications,
        Application.load(app) in [:ok, {:error, {:already_loaded, app}}],
        module <- Application.spec(app, :modules) || [],
        into: MapSet.new(),
        do: module
  end

  defp restore(nil), do: :persistent_term.erase(@state)
  defp restore(state), do: :persistent_term.put(@state, state)

  defp index_by_module(entries) do
    Enum.reduce(entries, %{}, fn
      {{:macro, module, file, function, source, position}, count}, evidence ->
        key = {file, module, function, source, position}
        Map.update(evidence, module, %{events: %{key => count}}, fn entry ->
          Map.update(entry, :events, %{key => count}, &Map.put(&1, key, count))
        end)

      {{:beam, module}, observed}, evidence ->
        Map.update(evidence, module, %{beam: observed}, &Map.put(&1, :beam, observed))

      # Keyed by file, beside the modules, which are atoms.
      {{:defaults, _file} = key, defaults}, evidence ->
        Map.put(evidence, key, defaults)
    end)
  end

  # The project scheduler's worker and Parser.compile_file/1 call this with
  # each tree they parse for the compiler. While a compile is captured, it
  # records the default arguments the tree declares, all that from_project/4
  # needs of it, so the file is not parsed again. Two parses of one file in
  # a capture that declare other defaults make its record ambiguous.
  def parsed(file, forms) when is_binary(file) do
    case :persistent_term.get(@state, nil) do
      {table, _standard} ->
        key = {:defaults, Path.expand(file)}
        defaults = DefaultMacroOrigins.defaults(forms)

        if not :ets.insert_new(table, {key, defaults}) do
          case :ets.lookup(table, key) do
            [{^key, ^defaults}] -> :ok
            _ -> :ets.insert(table, {key, :ambiguous})
          end
        end

      nil ->
        :ok
    end

    :ok
  end

  def parsed?(evidence, file), do: Map.has_key?(evidence, {:defaults, Path.expand(file)})

  def trace({:on_module, beam, _warnings}, env) do
    case :persistent_term.get(@state, nil) do
      {table, _standard} ->
        key = {:beam, env.module}
        if not :ets.insert_new(table, {key, digest(beam)}), do: :ets.insert(table, {key, :ambiguous})

      nil -> :ok
    end

    :ok
  end

  def trace({kind, metadata, origin, name, arity}, %{function: function} = env)
      when kind in [:imported_macro, :remote_macro] and not is_nil(function) do
    case :persistent_term.get(@state, nil) do
      {table, standard} ->
        if MapSet.member?(standard, origin) do
          position = {metadata[:line] || env.line, metadata[:column]}
          key = {:macro, env.module, Path.expand(env.file), function, {origin, name, arity}, position}
          :ets.update_counter(table, key, 1, {key, 0})
        end

      nil ->
        :ok
    end

    :ok
  end

  def trace(_event, _env), do: :ok

  def definitions(evidence, module, beam, ast, file) do
    # A cached Mix binary can appear in the exchange with no expansion events.
    # Require a trace from the compiler that emitted these exact bytes.
    with {:ok, %{beam: observed} = captured} <- Map.fetch(evidence, module),
         true <- observed == digest(beam),
         {:ok, origins} <-
           source_definitions(Map.get(captured, :events, %{}), DefaultMacroOrigins.defaults(ast), Path.expand(file)) do
      {:ok, observed, origins}
    else
      _ -> :unmeasured
    end
  end

  # The project's compiler parsed the file, and the scheduler's worker or
  # Parser.compile_file/1 recorded the default arguments of the tree as it
  # did (parsed/2): the tree the compiler traced, read once, by our parser.
  # A file no parse recorded in this capture, as one a cached build did not
  # compile, is unmeasured, as is the module of a cached beam.
  def from_project(evidence, module, beam, file) when is_binary(file) do
    file = Path.expand(file)

    with {:ok, %{beam: observed} = captured} <- Map.fetch(evidence, module),
         true <- observed == digest(beam),
         {:ok, defaults} when is_map(defaults) <- Map.fetch(evidence, {:defaults, file}),
         {:ok, origins} <- source_definitions(Map.get(captured, :events, %{}), defaults, file) do
      {:ok, observed, origins}
    else
      _ -> :unmeasured
    end
  end

  def from_project(_evidence, _module, _beam, _file), do: :unmeasured

  def by_function({:ok, _digest, origins}, module) do
    for {{^module, function}, macros} <- origins, into: %{}, do: {function, macros}
  end

  def by_function(:unmeasured, _module), do: nil

  defp digest(beam), do: :crypto.hash(:sha256, beam)

  defp source_definitions(events, defaults, file) do
    case DefaultMacroOrigins.attribute(defaults, file, events) do
      {origins, []} -> {:ok, origins}
      {_origins, _ambiguous} -> :unmeasured
    end
  end
end
