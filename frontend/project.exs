Code.require_file("reach.exs", __DIR__)
Code.require_file("erlang.exs", __DIR__)
Code.require_file("runtime_config.exs", __DIR__)
Code.require_file("parallel_compiler.exs", __DIR__)
Code.require_file("stdlib.exs", __DIR__)

defmodule ExNative.Frontend.MacroTracer do
  @moduledoc false
  # A compiler tracer for the in-process Mix compile. Building a project runs
  # the code of the macros it expands, with the builder's privileges
  # (decision 0010), so the frontend counts the expansions of each macro
  # module outside Elixir's own library and reports them. Compiler processes
  # run the tracer concurrently, so counts go to a public table.
  @table :exnative_macro_trace

  def start do
    if :ets.whereis(@table) == :undefined do
      :ets.new(@table, [:named_table, :public, :set, write_concurrency: true])
    end

    # Elixir's own library spans the applications its distribution ships.
    own =
      for app <- [:elixir, :logger, :eex, :ex_unit, :iex, :mix],
          Application.load(app) in [:ok, {:error, {:already_loaded, app}}],
          module <- Application.spec(app, :modules) || [],
          into: MapSet.new(),
          do: module

    :persistent_term.put({__MODULE__, :elixir}, own)
  end

  def expansions do
    @table |> :ets.tab2list() |> Map.new()
  end

  def trace({kind, _meta, module, _name, _arity}, _env) when kind in [:remote_macro, :imported_macro] do
    unless MapSet.member?(:persistent_term.get({__MODULE__, :elixir}), module) do
      :ets.update_counter(@table, module, 1, {module, 0})
    end

    :ok
  end

  def trace(_event, _env), do: :ok
end

defmodule ExNative.Frontend.Project do
  @moduledoc false
  alias ExNative.Frontend.{Capture, Erlang, OriginalMacroEvidence, Reach, RuntimeConfig, Stdlib}

  # The application key of library modules captured from the code path.
  @library {:exnative, :library}
  # The application key of modules from ExNative's own standard library.
  @stdlib {:exnative, :stdlib}

  def compile(path, entry \\ nil) do
    {result, emitted} =
      Code.with_diagnostics(fn ->
        try do
          Mix.start()
          # Mix compiles the project and its Mix dependencies with the
          # frontend's scheduler, which parses with ExNative's parser
          # (frontend/parallel_compiler.exs).
          ExNative.Frontend.ParallelCompiler.install()
          ExNative.Frontend.MacroTracer.start()
          Mix.Project.in_project(:exnative_capture, Path.expand(path), fn _project ->
            Mix.Task.run("loadconfig")
            persistent_env = Mix.Tasks.Loadconfig.read_compile()
            arguments = ["--return-errors", "--no-listeners", "--tracer", inspect(ExNative.Frontend.MacroTracer)]
            {compilation, trace} = OriginalMacroEvidence.capture(fn -> Mix.Task.run("compile", arguments) end)
            case compilation do
              {status, diagnostics} when status in [:ok, :noop] ->
                {modules, applications, application_specs, runtime} = modules(path, entry, trace)
                persistent_env =
                  for {app, env} <- persistent_env, app in applications, {key, value} <- env,
                      is_atom(key),
                      do: {app, key, value}

                project =
                  Map.merge(
                    %{
                      modules: modules,
                      script_entry: nil,
                      applications: applications,
                      application_specs: application_specs,
                      application_env: environment(applications),
                      persistent_application_env: persistent_env,
                      macros: ExNative.Frontend.MacroTracer.expansions()
                    },
                    runtime
                  )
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

  defp modules(entry_source, entry, trace) do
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
    application_specs = application_specs(applications)
    bundled = Enum.map(application_specs, &elem(&1, 0))
    app_names = Enum.uniq(Keyword.keys(Stdlib.bootstrap_application_env()) ++ Keyword.keys(applications) ++ bundled)

    loaded =
      for {app, paths} <- applications,
          file <- paths |> Enum.flat_map(&Path.wildcard(Path.join(&1, "*.beam"))) |> Enum.uniq(),
          binary = File.read!(file),
          {module, info} <- debug_info(binary),
          do: {app, module, binary, info}

    {runtime, runtime_loaded} = runtime_loader(hd(roots), app_names)
    loaded = loaded ++ runtime_loaded

    case Enum.find(Enum.frequencies_by(loaded, &elem(&1, 1)), fn {_, count} -> count > 1 end) do
      {module, _} -> raise ArgumentError, "duplicate project or dependency module #{inspect(module)}"
      nil -> :ok
    end

    {reachable, functions, library} = reachable(loaded, roots, application_specs, entry)
    loaded =
      loaded ++
        for {module, {binary, info}} <- library do
          if Stdlib.binary(module),
            do: {@stdlib, module, binary, info},
            else: {@library, module, binary, Map.put(info, :library, true)}
        end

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
        generated =
          for {module, _binary, %{original_macro_origins: origins}} <- elixir, into: %{},
              do: {module, origins}
        compiled = Capture.compiled_modules(
          Enum.map(elixir, fn {module, binary, _info} -> {module, binary} end),
          {:project, trace}
        )

        converted =
          for {module, info} <- Map.merge(compiled, translated), into: %{} do
            info = Map.put(info, :project_source, info.file)
            info =
              case Map.fetch(generated, module) do
                {:ok, origins} -> Map.put(info, :original_macro_origins, origins)
                :error -> info
              end
            info = if app == @library, do: Map.put(info, :library, true), else: info
            info = if app == @stdlib, do: Map.merge(info, %{stdlib: true, original_macro_origins: Stdlib.macro_origins(module)}), else: info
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

    {captured, app_names, application_specs, runtime}
  end

  defp application_specs(applications) do
    files =
      applications
      |> Enum.flat_map(fn {_app, paths} ->
        Enum.flat_map(paths, &Path.wildcard(Path.join(&1, "*.app")))
      end)
      |> Kernel.++(pinned_application_resources(applications))
      |> Enum.uniq()

    for file <- files,
        {:ok, [{:application, app, properties}]} <- [:file.consult(String.to_charlist(file))] do
      _ = Application.load(app)
      metadata =
        case :application.get_all_key(app) do
          {:ok, metadata} -> Keyword.delete(metadata, :env)
          :undefined -> []
        end

      {app, file, Keyword.get(properties, :applications, []), Keyword.get(properties, :mod),
       metadata, Keyword.get(properties, :env, [])}
    end
  end

  defp pinned_application_resources(applications) do
    # Mix can list Logger as an application dependency without a Mix.Dep.
    # Capture its resource before separately resolving any reachable code.
    for app <- [:logger],
        not Keyword.has_key?(applications, app),
        path when is_list(path) <- [:code.lib_dir(app)],
        do: Path.join([List.to_string(path), "ebin", Atom.to_string(app) <> ".app"])
  end

  defp native_application_callbacks(application_specs, graph, state) do
    for {:logger, _, _, {Logger.App, _}, _, _} <- application_specs,
        not Map.has_key?(graph, Logger.App),
        application_start_reached?(state),
        logger_referenced?(state, application_specs),
        binary = Stdlib.binary(Logger.App),
        is_binary(binary),
        {Logger.App, info} <- debug_info(binary),
        into: %{} do
      {Logger.App, {binary, info}}
    end
  end

  defp logger_referenced?(state, application_specs) do
    MapSet.member?(state.names, :logger) or MapSet.member?(state.values, :logger) or
      Enum.any?(application_specs, fn {_, _, dependencies, _, _, _} -> :logger in dependencies end)
  end

  defp application_start_reached?(state) do
    Enum.any?(state.external, fn
      {{module, name, arity}, _} when module in [Application, :application] -> startup_entry?(name, arity)
      {{:erlang, :apply, 3}, _} -> true
      _ -> false
    end) or Enum.any?(state.dynamic, fn %{function: {name, arity}} -> startup_entry?(name, arity) end)
  end

  defp startup_entry?(name, arity) when name in [:start, :ensure_started], do: arity in [1, 2]
  defp startup_entry?(:ensure_all_started, arity), do: arity in [1, 2, 3]
  defp startup_entry?(_, _), do: false

  # The module that evaluates config/runtime.exs, compiled as part of the
  # root application so its load/0 is reachable. When the script cannot be
  # evaluated natively, its path and the reason are reported instead, and
  # application environment reads are rejected.
  defp runtime_loader(app, applications) do
    case runtime_config() do
      nil ->
        {%{}, []}

      path ->
        case RuntimeConfig.build(path, applications) do
          {:ok, binary, origins} ->
            [{module, info}] = debug_info(binary)
            info = Map.put(info, :original_macro_origins, origins)
            {%{runtime_loader: module}, [{app, module, binary, info}]}

          {:error, reason} ->
            {%{runtime_config: path, runtime_config_error: reason}, []}
        end
    end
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

  # Capture and convert only the dependency functions reachable from the
  # project entry, the application callbacks, and the runtime loader.
  defp reachable(loaded, roots, application_specs, entry) do
    graph = Map.new(loaded, fn {_app, module, _binary, info} -> {module, graph_entry(info)} end)
    root_modules = for {app, module, _binary, _info} <- loaded, app in roots, do: module
    root_functions =
      for module <- root_modules, {name, arity} <- Map.keys(graph[module].definitions), do: {module, name, arity}
    callbacks =
      for {_app, _file, _dependencies, {module, _args}, _metadata, _env} <- application_specs,
          Map.has_key?(graph, module),
          mfa <- Reach.public(module, graph),
          do: mfa
    # The runtime configuration loader runs before the entry.
    loader = RuntimeConfig.module()
    loader_functions = if Map.has_key?(graph, loader), do: Reach.public(loader, graph), else: []
    # A provider named by Mix configuration can be selected by a native
    # entry without the module atom occurring in any source function.
    provider = Application.get_env(:elixir, :time_zone_database)
    configured_callbacks = Reach.time_zone_callbacks(provider, graph)

    roots =
      case entry_roots(entry, graph, root_modules) do
        [] -> root_functions ++ callbacks ++ configured_callbacks
        entry_functions -> entry_functions ++ callbacks ++ loader_functions ++ configured_callbacks
      end
    {state, library} = library_waves(graph, roots, application_specs)
    {MapSet.union(state.modules, MapSet.new(root_modules)), state.seen, library}
  end

  defp graph_entry(info) do
    definitions = Map.new(info.definitions, fn {key, kind, _meta, clauses} -> {key, {kind, clauses}} end)
    %{file: info.file, definitions: definitions}
  end

  # Standard library and OTP functions without a native adapter compile from
  # their own definitions. Each wave asks the compiler which newly reached
  # calls its adapters implement, loads the modules behind the others, and
  # walks again, until no new module is needed. Without the compiler's
  # query, as when the frontend runs on its own, library calls stay external.
  defp library_waves(graph, roots, application_specs) do
    case System.get_env("EXN_ADAPTER_QUERY") do
      nil -> {Reach.walk(graph, roots), %{}}
      query -> library_waves(graph, roots, query, %{}, MapSet.new(), MapSet.new(), [], application_specs)
    end
  end

  defp library_waves(graph, roots, query, library, stop, asked, pending, application_specs) do
    state = Reach.walk(graph, roots, stop)
    candidates = Enum.uniq(pending ++ Map.keys(state.external)) |> Enum.reject(&MapSet.member?(asked, &1))
    adapted = adapted(query, candidates)
    stop = MapSet.union(stop, adapted)
    asked = MapSet.union(asked, MapSet.new(candidates))

    modules =
      for {module, _, _} = mfa <- candidates,
          not MapSet.member?(adapted, mfa),
          not Map.has_key?(graph, module),
          not Map.has_key?(library, module),
          uniq: true,
          do: module

    found = for module <- modules, entry = library_module(module), entry != nil, into: %{}, do: {module, entry}
    callbacks = native_application_callbacks(application_specs, graph, state)
    found = Map.merge(found, callbacks)

    if found == %{} do
      {Reach.walk(graph, roots, stop), library}
    else
      graph = Enum.reduce(found, graph, fn {module, {_binary, info}}, graph -> Map.put(graph, module, graph_entry(info)) end)
      roots = roots ++ Enum.flat_map(Map.keys(callbacks), &Reach.public(&1, graph))
      # Local calls within a loaded module may also have adapters.
      pending = for {module, {_binary, info}} <- found, {{name, arity}, _, _, _} <- info.definitions, do: {module, name, arity}
      library_waves(graph, roots, query, Map.merge(library, found), stop, asked, pending, application_specs)
    end
  end

  defp adapted(_query, []), do: MapSet.new()

  defp adapted(query, mfas) do
    lines = Map.new(mfas, fn {module, name, arity} ->
      {Enum.join([module |> Atom.to_string() |> String.replace_prefix("Elixir.", ""), name, arity], "\t"), {module, name, arity}}
    end)
    output = query_adapters(query, Enum.map(Map.keys(lines), &[&1, ?\n]))
    for line <- String.split(output, "\n", trim: true), into: MapSet.new(), do: Map.fetch!(lines, line)
  end

  defp query_adapters(query, contents) do
    name = "exnative-adapted-#{System.pid()}-#{System.unique_integer([:positive])}.tsv"
    path = Path.join(System.tmp_dir!(), name)

    case File.open(path, [:write, :binary, :raw, :exclusive]) do
      {:ok, file} ->
        try do
          result =
            try do
              :file.write(file, contents)
            after
              :ok = File.close(file)
            end

          case result do
            :ok ->
              {output, 0} = System.cmd(query, ["adapted", path])
              output

            {:error, reason} ->
              raise File.Error, reason: reason, action: "write to file", path: path
          end
        after
          File.rm(path)
        end

      {:error, :eexist} ->
        # A shared temporary directory may span more than one PID namespace.
        query_adapters(query, contents)

      {:error, reason} ->
        raise File.Error, reason: reason, action: "open file", path: path
    end
  end

  # A standard library or OTP module with debug information. Preloaded
  # modules, protocols, and modules that do not translate stay external.
  # ExNative's own module comes first, and an installed module is never
  # captured once ours exists, so a function ours lacks is a compile error
  # (decision 0010).
  defp library_module(module) do
    case Stdlib.binary(module) do
      nil ->
        installed_module(module)

      binary ->
        [{^module, info}] = debug_info(binary)
        {binary, info}
    end
  end

  defp installed_module(module) do
    with path when is_list(path) <- :code.which(module),
         {:ok, binary} <- File.read(path),
         [{^module, info}] <- debug_info(binary),
         false <- Map.has_key?(info, :translation_error),
         false <- Enum.any?(info.definitions, &match?({{:__protocol__, 1}, _, _, _}, &1)) do
      {binary, info}
    else
      _ -> nil
    end
  rescue
    _ -> nil
  end

  defp entry_roots(nil, graph, root_modules) do
    # Match the compiler's selection of a unique public main/0 in the
    # root applications. Other root functions can draw in unused libraries.
    entries =
      for module <- root_modules,
          match?({:def, _}, graph[module].definitions[{:main, 0}]),
          do: {module, :main, 0}

    case entries do
      [entry] -> [entry]
      _ -> []
    end
  end

  defp entry_roots(entry, graph, _root_modules) do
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
