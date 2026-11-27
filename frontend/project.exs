Code.require_file("reach.exs", __DIR__)
Code.require_file("erlang.exs", __DIR__)

defmodule ExNative.Frontend.Project do
  @moduledoc false
  alias ExNative.Frontend.{Capture, Erlang, Reach}

  def compile(path, entry \\ nil) do
    {result, emitted} =
      Code.with_diagnostics(fn ->
        try do
          Mix.start()
          Mix.Project.in_project(:exnative_capture, Path.expand(path), fn _project ->
            Mix.Task.run("loadconfig")
            case Mix.Task.run("compile", ["--return-errors", "--no-listeners"]) do
              {status, diagnostics} when status in [:ok, :noop] ->
                {modules, applications} = modules(path, entry)
                project = %{
                  modules: modules,
                  script_entry: nil,
                  applications: applications,
                  application_env: environment(applications),
                  runtime_config: runtime_config()
                }
                {:ok, project, diagnostics}

              {:error, diagnostics} ->
                {:error, RuntimeError.exception("Mix project compilation failed"), diagnostics}
            end
          end)
        rescue
          error -> {:error, error, []}
        catch
          :exit, {:shutdown, 1} ->
            {:error, RuntimeError.exception("Mix project compilation failed"), []}
        end
      end)

    {result, returned} =
      case result do
        {:ok, project, diagnostics} ->
          {{:ok, project}, diagnostics}

        {:error, error, diagnostics} ->
          {{:error, error}, diagnostics}
      end

    diagnostics =
      (emitted ++ Enum.map(returned, &normalize_diagnostic/1))
      |> Enum.uniq_by(&{&1.file, &1.position, &1.severity, &1.message})

    {result, diagnostics}
  end

  defp modules(entry_source, entry) do
    config = Mix.Project.config()
    roots = if config[:app], do: [config[:app]], else: Map.keys(Mix.Project.apps_paths() || %{})
    root_paths =
      for app <- roots do
        path =
          if config[:app] do
            Mix.Project.compile_path()
          else
            Path.join([Mix.Project.build_path(), "lib", Atom.to_string(app), "ebin"])
          end
        {app, [path]}
      end
    dependency_paths =
      for dependency <- Mix.Dep.cached(), dependency.app not in roots,
        do: {dependency.app, Mix.Dep.load_paths(dependency)}
    applications = root_paths ++ dependency_paths

    loaded =
      for {app, paths} <- applications,
          file <- paths |> Enum.flat_map(&Path.wildcard(Path.join(&1, "*.beam"))) |> Enum.uniq(),
          binary = File.read!(file),
          {module, info} <- debug_info(binary),
          do: {app, module, binary, info}

    case Enum.find(Enum.frequencies_by(loaded, &elem(&1, 1)), fn {_, count} -> count > 1 end) do
      {module, _} -> raise ArgumentError, "duplicate project or dependency module #{inspect(module)}"
      nil -> :ok
    end

    {reachable, functions} = reachable(loaded, roots, applications, entry)

    for {_app, module, _binary, %{translation_error: reason}} <- loaded, MapSet.member?(reachable, module) do
      raise ArgumentError, "cannot translate reached Erlang module #{inspect(module)}: #{reason}"
    end

   captured =
      loaded
      |> Enum.filter(fn {_app, module, _binary, _info} -> MapSet.member?(reachable, module) end)
      |> Enum.group_by(&elem(&1, 0), fn {_app, module, binary, info} -> {module, binary, info} end)
      |> Enum.reduce(%{}, fn {app, entries}, modules ->
        {erlang, elixir} = Enum.split_with(entries, fn {_module, _binary, info} -> Map.has_key?(info, :erlang_natives) end)
        translated = Map.new(erlang, fn {module, _binary, info} -> {module, info} end)
        compiled = Capture.compiled_modules(Enum.map(elixir, fn {module, binary, _info} -> {module, binary} end))

        converted =
          for {module, info} <- Map.merge(compiled, translated), into: %{} do
            info = Map.put(info, :project_source, info.file)
            info =
              if app in roots do
                Map.put(info, :entry_source, entry_source)
              else
                # Struct construction reads the generated __struct__ functions.
                kept = Enum.filter(info.definitions, fn {{name, arity}, _, _, _} ->
                  name == :__struct__ or MapSet.member?(functions, {module, name, arity})
                end)
                %{info | definitions: kept}
              end
            {module, info}
          end
        Map.merge(modules, converted)
      end)

    {captured, Enum.map(applications, &elem(&1, 0))}
  end

  # The application environment a release of this project starts with: each
  # application's .app defaults overridden by the loaded configuration. Mix
  # loaded the configuration persistently, so loading the application now
  # keeps configured values over defaults.
  defp environment(applications) do
    for app <- applications, _ = Application.load(app), {key, value} <- Application.get_all_env(app),
        is_atom(key),
        do: {app, key, value}
  end

  # Mix evaluates config/runtime.exs before running a project. Report it so
  # the compiler never reads configuration without it.
  defp runtime_config do
    path = Mix.Project.config()[:config_path] |> Path.dirname() |> Path.join("runtime.exs") |> Path.expand()
    if File.regular?(path), do: path
  end

  defp debug_info(binary) do
    case :beam_lib.chunks(binary, [:debug_info]) do
      {:ok, {module, [debug_info: {:debug_info_v1, :elixir_erl, {:elixir_v1, info, _specs}}]}} ->
        [{module, info}]

      {:ok, {module, [debug_info: {:debug_info_v1, :erl_abstract_code, _}]}} ->
        [{module, erlang_info(module, binary)}]

      {:ok, {_module, _chunks}} -> []
      {:error, _, reason} -> raise ArgumentError, "invalid project bytecode: #{inspect(reason)}"
    end
  end

  # Erlang modules are translated into the definition format of Elixir
  # debug information. The Elixir-specific bytecode frames do not apply.
  defp erlang_info(module, binary) do
    case Erlang.from_beam(binary) do
      {:ok, translated} ->
        %{
          module: module,
          file: translated.file,
          definitions: translated.definitions,
          erlang_natives: translated.natives,
          typespecs: translated.specs,
          compile_opts: [],
          anonymous_origins: %{},
          origin_replay: nil,
          with_frames: %{},
          float_frames: %{},
          receive_timeout_frames: %{}
        }

      {:error, reason} ->
        %{module: module, file: "nofile", definitions: [], erlang_natives: [], translation_error: inspect(reason)}
    end
  rescue
    error ->
      %{module: module, file: "nofile", definitions: [], erlang_natives: [], translation_error: Exception.message(error)}
  end

  # Capture and convert only the dependency functions reachable from the root
  # project, the application callbacks, and an explicit entry. Conversion
  # cost and frame size otherwise grow with every module of every dependency.
  defp reachable(loaded, roots, applications, entry) do
    graph =
      Map.new(loaded, fn {_app, module, _binary, info} ->
        definitions = Map.new(info.definitions, fn {key, kind, _meta, clauses} -> {key, {kind, clauses}} end)
        {module, %{file: info.file, definitions: definitions}}
      end)
    root_modules = for {app, module, _binary, _info} <- loaded, app in roots, do: module
    root_functions =
      for module <- root_modules, {name, arity} <- Map.keys(graph[module].definitions), do: {module, name, arity}
    callbacks =
      for {_app, paths} <- applications,
          file <- Enum.flat_map(paths, &Path.wildcard(Path.join(&1, "*.app"))),
          {:ok, [{:application, _, properties}]} <- [:file.consult(String.to_charlist(file))],
          {module, _args} <- [Keyword.get(properties, :mod)],
          Map.has_key?(graph, module),
          mfa <- Reach.public(module, graph),
          do: mfa
    state = Reach.walk(graph, root_functions ++ callbacks ++ entry_roots(entry, graph))
    {MapSet.union(state.modules, MapSet.new(root_modules)), state.seen}
  end

  defp entry_roots(nil, _graph), do: []

  defp entry_roots(entry, graph) do
    with [function, arity] <- String.split(entry, "/"),
         {arity, ""} <- Integer.parse(arity),
         [_ | _] = parts <- String.split(function, "."),
         {module_parts, [name]} = Enum.split(parts, -1),
         module_name = Enum.join(module_parts, "."),
         module when not is_nil(module) <-
           Enum.find(Map.keys(graph), &(Atom.to_string(&1) in [module_name, "Elixir." <> module_name])) do
      [{module, String.to_atom(name), arity}]
    else
      _ -> []
    end
  end

  defp normalize_diagnostic(diagnostic) do
    %{
      file: diagnostic.file,
      position: diagnostic.position,
      severity: diagnostic.severity,
      message: diagnostic.message,
      span: Map.get(diagnostic, :span),
      stacktrace: Map.get(diagnostic, :stacktrace, [])
    }
  end
end
