Code.require_file("stdlib.exs", __DIR__)
Code.require_file("native_helper_selection.exs", __DIR__)
Code.require_file("map_paths.exs", __DIR__)
Code.require_file("derived_inspect.exs", __DIR__)

defmodule ExNative.Frontend.Exchange do
  alias ExNative.Frontend.{Bindings, Capture, Closures, DerivedInspect, EnumerableDelegates, MapPaths, NativeHelperSelection, OriginalMacroEvidence, Parser, Stdlib}

  # Matches the compiler's frame limit.
  @max_frame 512 * 1024 * 1024
  @frame_files {__MODULE__, :frame_files}
  @derived_inspect {__MODULE__, :derived_inspect}
  @ansi_fragments Map.new(
    Enum.flat_map(IO.ANSI.__info__(:functions), fn
      {name, 0} ->
        try do
          [{name, name |> IO.ANSI.format_fragment(true) |> IO.iodata_to_binary()}]
        rescue
          ArgumentError -> []
        end

      _ -> []
    end)
  )

  def write(source_path, output, entry \\ nil) do
    single_file? = not File.dir?(source_path)

    {result, diagnostics} =
      if not single_file? do
        apply(ExNative.Frontend.Project, :compile, [source_path, entry])
      else
        Capture.compile(File.read!(source_path), source_path)
      end
    result = require_supported_startup(result)
    diagnostics = Enum.map(diagnostics, &diagnostic(&1, source_path))
    diagnostics = macro_note(result) ++ diagnostics

    packet =
      case result do
        {:ok, %{modules: modules, script_entry: entry} = project} ->
          packet = %{
            status: "ok",
            functions: definitions(modules, source_path),
            diagnostics: diagnostics,
            frontend_directory: Stdlib.frontend_directory()
          }
          packet = add_project(packet, project, source_path)
          packet = add_bootstrap_application_metadata(packet, source_path)
          packet = add_atom_seeds(packet)
          packet = add_available_modules(packet, modules)

          case entry do
            {module, name} -> Map.put(packet, :script_entry, %{module: module_name(module), name: Atom.to_string(name)})
            nil -> packet
          end

        {:error, error} ->
          # Cached sources and runtime configuration are checked outside
          # a Mix worker. Report the file instead of the project directory.
          file = if is_struct(error, Parser.MissingElse), do: error.file, else: source_path
          %{status: "source_error", diagnostics: add_error(diagnostics, error, file)}
      end

    # Spans name their file by its index in a table written ahead of the
    # packet, instead of repeating its path in every span.
    Process.put(@frame_files, %{})
    payload = JSON.encode_to_iodata!(packet, &encode/2)
    files = Process.delete(@frame_files) |> Enum.sort_by(&elem(&1, 1)) |> Enum.map(&elem(&1, 0))
    table = JSON.encode_to_iodata!(files)

    sections =
      for section <- [table, payload] do
        size = IO.iodata_length(section)

        if size > @max_frame do
          raise ArgumentError, "frontend frame of #{size} bytes exceeds #{@max_frame} bytes"
        end

        [<<size::32>>, section]
      end

    File.write!(output, [<<"EXNF", 2::16>> | sections], [:exclusive])
  end

  # Loading bytes during capture cannot replace running the hook in the
  # executable. Only the independent frontend emits boot checks.
  defp require_supported_startup({:ok, %{modules: modules}} = result) do
    case Enum.find(modules, fn {_, info} -> Keyword.has_key?(Map.get(info, :attributes, []), :on_load) end) do
      {module, _} ->
        {:error, ArgumentError.exception("@on_load in #{inspect(module)} requires the independent frontend")}
      nil -> result
    end
  end

  defp require_supported_startup(result), do: result

  # Runtime interning can observe existing atoms even when their definitions
  # are unreachable from the native entry. An embedded BEAM release knows every
  # atom of every loaded module, so keep the symbols and literals of all
  # captured source when the program converts text to atoms (decision 0011).
  # Calls are matched both as written and as the BIFs Elixir inlines them to.
  @atom_conversions [
    {"erlang", "list_to_atom", 1},
    {"erlang", "list_to_existing_atom", 1},
    {"erlang", "binary_to_atom", 1},
    {"erlang", "binary_to_atom", 2},
    {"erlang", "binary_to_existing_atom", 1},
    {"erlang", "binary_to_existing_atom", 2},
    {"List", "to_atom", 1},
    {"List", "to_existing_atom", 1},
    {"String", "to_atom", 1},
    {"String", "to_existing_atom", 1}
  ]

  # The modules a BEAM node running this project could load: the project, its
  # dependencies, and the pinned Elixir and OTP applications, which are the
  # modules preloaded in the VM and those whose BEAM file is in a directory of
  # the code path. UndefinedFunctionError messages say whether a missing
  # function's module is available. The frontend's own VM has also loaded
  # modules no such node has, which are left out: the frontend's, ExNative's
  # standard library and native helpers, and the modules Elixir compiles to
  # evaluate code (elixir_compiler_N), whose number depends on how much the
  # frontend compiled. A single-file program's own modules are compiled in
  # memory, not on the code path, so the program's modules join the list.
  # The code path's directories are listed as :code.all_available/0 lists
  # them. Filtering that function's result by each file's directory instead
  # took three times the reductions with the pinned Elixir's code path, 930
  # thousand against 300 thousand.
  defp add_available_modules(packet, modules) do
    preloaded = for module <- :erlang.pre_loaded(), do: Atom.to_string(module)

    path =
      for directory <- :code.get_path(),
          {:ok, names} <- [:erl_prim_loader.list_dir(directory)],
          name <- names,
          :filename.extension(name) == ~c".beam",
          do: name |> :filename.rootname() |> List.to_string()

    own = for module <- Map.keys(modules), do: Atom.to_string(module)
    available = (preloaded ++ path ++ own) |> Enum.uniq() |> Enum.sort()
    Map.put(packet, :available_modules, available)
  end

  defp add_atom_seeds(%{functions: functions} = packet) do
    needed =
      Enum.any?(functions, fn definition ->
        Enum.any?(@atom_conversions, fn {module, name, arity} ->
          function_reference?(definition.implementation, module, name, arity)
        end)
      end)

    if needed do
      atoms =
        Enum.reduce(functions, MapSet.new(), fn definition, atoms ->
          atoms = atoms |> MapSet.put(definition.module_atom) |> MapSet.put(definition.name)
          atom_literals(definition.implementation, atoms)
        end)

      Map.put(packet, :static_atoms, Enum.sort(atoms))
    else
      packet
    end
  end

  defp atom_literals(%{kind: "atom", value: name}, atoms), do: MapSet.put(atoms, name)
  defp atom_literals(value, atoms) when is_map(value), do: atom_literals(Map.values(value), atoms)
  defp atom_literals(value, atoms) when is_list(value), do: Enum.reduce(value, atoms, &atom_literals/2)
  defp atom_literals(_value, atoms), do: atoms

  # Building ran the code of these macros at compile time.
  defp macro_note({:ok, %{macros: macros}}) when map_size(macros) > 0 do
    names = macros |> Map.keys() |> Enum.map(&inspect/1) |> Enum.sort()

    [
      %{
        code: "EXN-MACROS",
        severity: "info",
        message: "compiling ran macro code from #{length(names)} module(s): #{Enum.join(names, ", ")}",
        span: nil,
        path: []
      }
    ]
  end

  defp macro_note(_result), do: []

  # Mix projects also carry their application environment and whether
  # config/runtime.exs would run before the application.
  defp add_project(packet, %{applications: applications} = project, source_path) do
    file =
      [Path.join([source_path, "config", "config.exs"]), Path.join(source_path, "mix.exs")]
      |> Enum.find(&File.regular?/1)
      |> Path.expand()

    environment =
      for {app, key, value} <- project.application_env do
        environment_entry(app, key, value, file)
      end

    application_specs =
      for {app, path, dependencies, callback, metadata, defaults} <- project.application_specs do
        persisted =
          for {^app, key, value} <- project.persistent_application_env, into: %{} do
            {Atom.to_string(key), environment_value("persistent_application_env.#{app}.#{key}", value, file)}
          end

        %{app: Atom.to_string(app), dependencies: Enum.map(dependencies, &Atom.to_string/1),
          included: Enum.map(Keyword.get(metadata, :included_applications, []), &Atom.to_string/1),
          start: application_start(app, callback, path),
          modules: Enum.map(Keyword.get(metadata, :modules, []), &Atom.to_string/1),
          defaults: Map.new(for {key, value} <- defaults, is_atom(key), do:
            {Atom.to_string(key), environment_value("application_defaults.#{app}.#{key}", value, path)}),
          persisted: persisted,
          metadata: application_metadata(app, metadata, path)}
      end

    Map.merge(packet, %{
      applications: Enum.map(applications, &Atom.to_string/1),
      application_specs: application_specs,
      application_env: environment,
      runtime_config: Map.get(project, :runtime_config),
      runtime_config_error: Map.get(project, :runtime_config_error),
      runtime_loader: project |> Map.get(:runtime_loader) |> loader_name()
    })
  end

  defp add_project(packet, _project, source_path) do
    defaults = Stdlib.bootstrap_application_env()

    environment =
      for {app, entries} <- defaults, {key, value} <- entries do
        environment_entry(app, key, value, source_path)
      end

    Map.merge(packet, %{
      applications: Enum.map(Keyword.keys(defaults), &Atom.to_string/1),
      application_env: environment
    })
  end

  defp add_bootstrap_application_metadata(packet, source_path) do
    existing = Map.get(packet, :application_specs, [])

    case bootstrap_application_metadata(packet, existing, source_path) do
      [] ->
        packet

      bootstrap ->
        Map.merge(packet, %{
          application_specs: existing ++ bootstrap,
          applications: Enum.uniq(packet.applications ++ Enum.map(bootstrap, & &1.app))
        })
    end
  end

  defp bootstrap_application_metadata(packet, existing, source_path) do
    queries = [
      {"Application", "get_application", 1},
      {"Application", "spec", 1},
      {"Application", "spec", 2},
      {"application", "get_application", 1},
      {"application", "get_key", 2},
      {"application", "get_all_key", 1}
    ]

    if Enum.any?(packet.functions, fn %{implementation: implementation} ->
         Enum.any?(queries, fn {module, name, arity} ->
           function_reference?(implementation, module, name, arity)
         end)
       end) do
      for app <- [:kernel, :stdlib, :elixir],
          name = Atom.to_string(app),
          not Enum.any?(existing, &(&1.app == name)),
          {:ok, metadata} <- [:application.get_all_key(app)] do
        %{
          app: name,
          dependencies: Enum.map(Keyword.fetch!(metadata, :applications), &Atom.to_string/1),
          included: Enum.map(Keyword.fetch!(metadata, :included_applications), &Atom.to_string/1),
          start: nil,
          modules: Enum.map(Keyword.fetch!(metadata, :modules), &Atom.to_string/1),
          metadata: application_metadata(app, Keyword.delete(metadata, :env), source_path)
        }
      end
    else
      []
    end
  end

  defp application_metadata(app, metadata, file) do
    Map.new(metadata, fn {key, value} ->
      id = "application_specs.#{app}.property.#{key}"
      {Atom.to_string(key), expression(Macro.escape(value), id, file, nil)}
    end)
  end

  defp application_start(app, {module, argument}, file) do
    id = "application_specs.#{app}.argument"
    %{module: module_name(module), argument: expression(Macro.escape(argument), id, file, nil)}
  end

  defp application_start(_app, nil, _file), do: nil

  defp loader_name(nil), do: nil
  defp loader_name(module), do: module |> Atom.to_string() |> String.replace_prefix("Elixir.", "")

  defp environment_entry(app, key, value, file) do
    %{app: Atom.to_string(app), key: Atom.to_string(key),
      value: environment_value("application_env.#{app}.#{key}", value, file)}
  end

  defp environment_value(id, value, file) do
    try do
      expression(Macro.escape(value), id, file, nil)
    rescue
      ArgumentError ->
        %{id: id, span: span(file, [], nil), node: unsupported("application environment value #{inspect(value)}")}
    end
  end

  defp definitions(modules, file) do
    {derived, modules} = DerivedInspect.take(modules)
    Process.put(@derived_inspect, derived)
    source = module_definitions(modules, file, module_params_table(modules))
    # Native protocol dispatch and exception formatting can reach owned definitions
    # beyond the calls captured by the Mix loader.
    captured = MapSet.new(source, &function_key/1)
    stdlib =
      source
      |> stdlib_definitions(modules, [], true)
      |> Enum.reject(&MapSet.member?(captured, function_key(&1)))
    helpers = native_helper_definitions(source ++ stdlib)
    helper_keys = MapSet.new(helpers, &function_key/1)
    source = Enum.reject(source, &replaced_library_definition?(&1, helper_keys))
    loaded = Enum.uniq_by(stdlib, & &1.module_atom) |> Enum.map(&String.to_existing_atom(&1.module_atom))
    helper_stdlib = stdlib_definitions(helpers, modules, loaded)
    supplied = Enum.map(helpers ++ stdlib ++ helper_stdlib ++ library_definitions(source, modules),
      &Map.put(&1, :native_helper, true))
    replays = for {module, %{origin_replay: replay}} <- modules, is_function(replay, 0),
      into: %{}, do: {Atom.to_string(module), replay}

    (source ++ supplied)
    |> EnumerableDelegates.add()
    |> MapPaths.rewrite()
    |> Closures.lift(replays)
    |> Enum.map(&%{&1 | implementation: Bindings.normalize(&1.implementation)})
  end

  defp function_key(definition), do: {definition.module_atom, definition.name, definition.arity}

  # A helper may be selected after the Mix loader captured the same library
  # arity. Keep the independent helper and the library's other definitions.
  defp replaced_library_definition?(%{provenance: "library:" <> _} = definition, helper_keys),
    do: MapSet.member?(helper_keys, function_key(definition))

  defp replaced_library_definition?(_definition, _helper_keys), do: false

  defp native_helper_definitions(source) do
    source |> NativeHelperSelection.select() |> Enum.flat_map(&native_helper_module/1)
  end

  defp native_helper_module(file) do
    source = Path.join("native_helpers", file)
    {{compiled, trace}, diagnostics} =
      Code.with_diagnostics(fn ->
        OriginalMacroEvidence.capture(fn -> Parser.compile_file(Path.join(__DIR__, source)) end)
      end)
    if diagnostics != [], do: raise(ArgumentError, "#{source} failed to compile cleanly")

    infos =
      Map.new(Capture.compiled_modules(compiled, {:project, trace}), fn {module, info} ->
        {Stdlib.public(module), Map.put(info, :project_source, Path.join("frontend", source))}
      end)

    module_definitions(infos, nil)
  end

  defp module_definitions(modules, file, table \\ nil) do
    table = table || module_params_table(modules)

    Enum.flat_map(Enum.sort(modules), fn {module, info} ->
      module_key = module
      file = Map.get(info, :project_source, file)
      # Captured standard library code is typed from its definitions; its
      # specifications are documentation, not contracts of this program.
      contracts = if Map.get(info, :library), do: %{}, else: specs(info.typespecs, file)
      module_atom = Atom.to_string(module)
      module = module_name(module)

      for {{name, arity} = key, visibility, meta, clauses} <- Enum.sort(info.definitions),
          visibility in [:def, :defp] do
        origin = span(file, meta, nil)
        id = "#{module}.#{name}/#{arity}"
        {clauses, constructor_fields} = struct_constructor(key, meta, clauses, module_key, modules)
        # Elixir blames clauses only for Elixir modules; a function clause
        # error in Erlang code reports just the arguments.
        heads? = not Map.has_key?(info, :erlang_natives)
        clauses = prepare_struct_calls(clauses, module_key, modules)
        body = implementation(clauses, id, file, origin, heads?)
        body = annotate_receive_timeout(body, Map.get(info.receive_timeout_frames, key), file)
        frames = Map.get(info.with_frames, key, [])
        {body, with_helpers} = annotate_with_frames(body, frames)
        origins =
          if constructor_fields do
            []
          else
            Enum.reject(Map.get(info.anonymous_origins, key, []), &MapSet.member?(with_helpers, {&1.name, &1.arity}))
          end
        float_frame = direct_float_frame(body, Map.get(Map.get(info, :float_frames, %{}), key))

        definition = %{
          module: module,
          module_atom: module_atom,
          name: Atom.to_string(name),
          arity: arity,
          function_mfa: if(body.kind == "clauses", do: Exception.format_mfa(String.to_existing_atom(module_atom), name, arity)),
          public: visibility == :def,
          direct_float_frame: float_frame,
          native_frame_file: native_frame_file(info, file, meta, clauses),
          span: origin,
          specs: Map.get(contracts, key, []),
          anonymous_origins: origins,
          module_params: Map.get(table, {module_key, name, arity}, []),
          implementation: body
        }

        definition =
          case Map.fetch(info, :entry_source) do
            {:ok, entry_source} -> Map.put(definition, :entry_source, entry_source)
            :error -> definition
          end

        # A native adapter, which is ExNative's own code, still serves a call
        # it covers ahead of a library definition, ours or captured.
        definition =
          if Map.get(info, :library) || Map.get(info, :stdlib),
            do: Map.put(definition, :adapter_fallback, true),
            else: definition
        definition =
          if constructor_fields do
            # The constructor body is synthesized from data. Its reducer and
            # error construction below come from ExNative's own helper.
            definition
            |> Map.put(:struct_constructor, %{
              fields: Enum.map(constructor_fields, &Atom.to_string/1),
              inspection: default_struct_inspection(module_key, constructor_fields)
            })
            |> Map.put(:original_macro_expansions, %{})
          else
            definition |> with_provenance(info, meta) |> with_macro_origins(info, key)
          end

        if name == :inspect and arity == 2 and String.starts_with?(module, "Inspect.")
            and ignores_inspect_options?(clauses) do
          Map.put(definition, :inspect_ignores_options, true)
        else
          definition
        end
      end
    end)
  end

  defp struct_constructor({:__struct__, 1}, meta, [{clause, [fields], [], body}] = clauses, module, modules) do
    with Kernel <- meta[:context],
         {:ok, defaults, declared} <- Capture.static_struct(module, modules),
         {:ok, required} <- struct_requirements(body) do
      initial = {:%{}, [], [{:__struct__, module} | defaults]}
      call = {{:., [], [ExNative.Native.StructConstructor, :construct]}, [], [fields, initial, module, required]}
      {[{clause, [fields], [], call}], declared}
    else
      _ -> {clauses, nil}
    end
  end

  defp struct_constructor(_key, _meta, clauses, _module, _modules), do: {clauses, nil}

  defp struct_requirements({{:., _, [Enum, :reduce]}, _, [_, {:%{}, _, _}, _]}), do: {:ok, []}

  # The list in the initializer preserves the given @enforce_keys order.
  # The debug-info field table records membership in declaration order.
  defp struct_requirements({:__block__, _, [{:=, _, [_, call]}, _]}) do
    case call do
      {{:., _, [Enum, :reduce]}, _, [_, {{:%{}, _, _}, required}, _]} when is_list(required) ->
        if Enum.all?(required, &is_atom/1), do: {:ok, required}, else: :unavailable

      _ ->
        :unavailable
    end
  end

  defp struct_requirements(_body), do: :unavailable

  defp default_struct_inspection(module, declared) do
    derived = Map.get(Process.get(@derived_inspect, %{}), module) || DerivedInspect.library(module)

    if derived || Inspect.impl_for(%{__struct__: module}) == Inspect.Any do
      labels = Map.new(declared, &{Atom.to_string(&1), Macro.inspect_atom(:key, &1)})
      %{name: Macro.inspect_atom(:literal, module), labels: labels, derived: derived}
    end
  end

  # Argument positions whose variable a function calls as a module, as in
  # `module.function(...)`, directly or by passing it on to such a position
  # of another function. This also includes the module and function atoms
  # passed to apply/3 and make_fun/3. Known atoms specialize the resulting calls and captures.
  # Scanner callbacks distinguish :eof from a character list. Preserve that
  # atom through calls that forward the input to a scanner clause.
  # A known replacement key similarly specializes the resulting map layout.
  defp module_params_table(modules) do
    facts =
      for {module, info} <- modules,
          {{name, arity}, visibility, _meta, clauses} <- info.definitions,
          visibility in [:def, :defp],
          do: {{module, name, arity}, module_param_facts(module, clauses)}

    table = Map.new(facts, fn {mfa, {direct, _calls}} -> {mfa, direct} end)
    calls = for {mfa, {_direct, calls}} <- facts, calls != [], do: {mfa, calls}

    table
    |> forward_module_params(calls)
    |> Map.new(fn {mfa, positions} -> {mfa, positions |> MapSet.to_list() |> Enum.sort()} end)
  end

  defp forward_module_params(table, calls) do
    next =
      Enum.reduce(calls, table, fn {mfa, edges}, table ->
        found =
          for {callee, pairs} <- edges,
              {callee_position, position} <- pairs,
              MapSet.member?(Map.get(table, callee, MapSet.new()), callee_position),
              into: MapSet.new(),
              do: position

        Map.update!(table, mfa, &MapSet.union(&1, found))
      end)

    if next == table, do: table, else: forward_module_params(next, calls)
  end

  # The parameter positions a function's clauses call as modules, and the
  # calls that pass a parameter on: {callee, [{callee position, position}]}.
  defp module_param_facts(module, clauses) do
    Enum.reduce(clauses, {MapSet.new(), []}, fn {_meta, args, _guards, body}, {direct, edges} ->
      positions = for {arg, index} <- Enum.with_index(args), version <- root_versions(arg), into: %{}, do: {version, index}
      direct = for {:eof, index} <- Enum.with_index(args), into: direct, do: index

      {_, {receivers, calls}} =
        Macro.prewalk(body, {[], []}, fn
          {:{}, _, [:get_until | fields]} = node, {receivers, calls}
          when length(fields) in [4, 5] ->
            [target, operation, _arguments] = Enum.take(fields, -3)
            {node, {root_versions(target) ++ root_versions(operation) ++ receivers, calls}}

          {{:., _, [target, operation]}, _, [argument | _]} = node, {receivers, calls}
          when {target, operation} in [
                 {Kernel, :struct!},
                 {:maps, :remove},
                 {:maps, :update},
                 {:exnative_bif, :calendar_wall_period},
                 {:exnative_bif, :calendar_utc_period},
                 {:exnative_bif, :calendar_day_rollover},
                 {:exnative_bif, :calendar_to_iso_days},
                 {:exnative_bif, :calendar_from_iso_days},
                 {:exnative_bif, :calendar_datetime_to_string},
                 {:exnative_bif, :calendar_naive_datetime_to_string},
                 {:exnative_bif, :calendar_time_to_day_fraction},
                 {:exnative_bif, :calendar_time_from_day_fraction},
                 {:exnative_bif, :calendar_iso_days_to_beginning_of_day},
                 {:exnative_bif, :calendar_iso_days_to_end_of_day},
                 {:exnative_bif, :calendar_valid_date},
                 {:exnative_bif, :calendar_valid_time},
                 {:exnative_bif, :calendar_date_to_string},
                 {:exnative_bif, :calendar_time_to_string}
               ] ->
            {node, {root_versions(argument) ++ receivers, calls}}

          {{:., _, [Map, :replace!]}, _, [_, key, _]} = node, {receivers, calls} ->
            {node, {root_versions(key) ++ receivers, calls}}

          {{:., _, [target, operation]}, _, [receiver, function, _arguments]} = node, {receivers, calls}
          when (operation == :apply and target in [:erlang, Kernel]) or
                 (operation == :make_fun and target == :erlang) ->
            {node, {root_versions(receiver) ++ root_versions(function) ++ receivers, calls}}

          {{:., _, [{name, meta, context}, function]}, _, call_args} = node, {receivers, calls}
          when is_atom(name) and is_list(meta) and is_atom(context) and is_atom(function) and is_list(call_args) ->
            {node, {List.wrap(meta[:version]) ++ receivers, calls}}

          {{:., _, [target, function]}, _, call_args} = node, {receivers, calls}
          when is_atom(target) and is_atom(function) and is_list(call_args) ->
            {node, {receivers, passed_on(calls, {target, function, length(call_args)}, call_args, positions)}}

          {function, meta, call_args} = node, {receivers, calls}
          when is_atom(function) and is_list(meta) and is_list(call_args) ->
            {node, {receivers, passed_on(calls, {module, function, length(call_args)}, call_args, positions)}}

          node, acc ->
            {node, acc}
        end)

      called = for version <- receivers, index = positions[version], index != nil, into: MapSet.new(), do: index
      {MapSet.union(direct, called), calls ++ edges}
    end)
  end

  defp passed_on(calls, callee, args, positions) do
    pairs =
      for {arg, callee_position} <- Enum.with_index(args),
          {name, meta, context} <- [arg],
          is_atom(name) and is_list(meta) and is_atom(context),
          position = positions[meta[:version]],
          position != nil,
          do: {callee_position, position}

    if pairs == [], do: calls, else: [{callee, pairs} | calls]
  end

  defp root_versions({name, meta, context}) when is_atom(name) and is_list(meta) and is_atom(context),
    do: List.wrap(meta[:version])

  defp root_versions({:=, _, [left, right]}), do: root_versions(left) ++ root_versions(right)
  defp root_versions(_pattern), do: []

  defp ignores_inspect_options?(clauses) do
    Enum.all?(clauses, fn
      {_, [_term, {:_, _, context}], _, _} when is_atom(context) ->
        true

      {_, [term, {name, meta, context}], guards, body}
          when is_atom(name) and is_list(meta) and is_atom(context) ->
        with {:ok, version} <- Keyword.fetch(meta, :version) do
          not Enum.any?([term, body | guards], fn expression ->
            {_, used?} = Macro.prewalk(expression, false, fn
              {^name, meta, ^context} = variable, used? when is_list(meta) ->
                {variable, used? or Keyword.get(meta, :version) == version}

              ast, used? -> {ast, used?}
            end)
            used?
          end)
        else
          :error -> false
        end

      _ -> false
    end)
  end

  defp native_frame_file(%{file: file, relative_file: relative}, file, meta, clauses)
       when is_binary(relative) and relative != file do
    ordinary_definition = fn metadata ->
      Enum.all?([:file, :keep, :context, :generated], &(not Keyword.has_key?(metadata, &1)))
    end

    if ordinary_definition.(meta) and
         Enum.all?(clauses, fn {metadata, _params, _guards, body} ->
           ordinary_definition.(metadata) and not has_explicit_source_file?(body)
         end) do
      relative
    end
  end

  defp native_frame_file(_info, _file, _meta, _clauses), do: nil

  defp has_explicit_source_file?(body) do
    {_, found} =
      Macro.prewalk(body, false, fn
        {_, metadata, _} = node, found when is_list(metadata) ->
          {node, found or Keyword.has_key?(metadata, :file) or Keyword.has_key?(metadata, :keep)}

        node, found -> {node, found}
      end)

    found
  end

  # Reachability keeps the used definitions. A Mix project can already hold
  # some definitions from an owned module discovered through a direct call.
  defp stdlib_definitions(source, modules, added, supplement \\ false) do
    references = module_references(source)

    called =
      for module <- Stdlib.provided(), module not in added,
          supplied_by_stdlib?(Map.get(modules, module), supplement),
          needed?(module_name(module), source, references),
          do: module

    if called == [] do
      []
    else
      compiled = Capture.compiled_modules(for(module <- called, do: {module, Stdlib.binary(module)}))
      infos =
        Map.new(compiled, fn {module, info} ->
          {module, Map.merge(info, %{project_source: info.file, stdlib: true, relative_file: Stdlib.relative_file(Stdlib.public(module)),
            original_macro_origins: Stdlib.macro_origins(module)})}
        end)
      definitions = module_definitions(infos, nil)
      definitions ++ stdlib_definitions(definitions, modules, added ++ called, supplement)
    end
  end

  defp supplied_by_stdlib?(nil, _), do: true
  defp supplied_by_stdlib?(%{stdlib: true}, supplement), do: supplement
  defp supplied_by_stdlib?(_, _), do: false

  defp needed?(module, definitions, references) do
    case module do
      "String.Chars." <> target -> MapSet.member?(references, module) or MapSet.member?(references, target)
      "proplists" -> MapSet.member?(references, module) or application_environment_options?(definitions)
      _ -> MapSet.member?(references, module)
    end
  end

  defp application_environment_options?(definitions) do
    calls = [
      {"Application", "put_env", 4},
      {"Application", "put_all_env", 2},
      {"Application", "delete_env", 3},
      {"application", "set_env", 4},
      {"application", "set_env", 2},
      {"application", "unset_env", 3}
    ]

    Enum.any?(calls, fn {module, name, arity} ->
      Enum.any?(definitions, &function_reference?(&1.implementation, module, name, arity))
    end)
  end

  # The names of the modules the definitions refer to, gathered in one walk,
  # so that deciding whether each module of ExNative's standard library is
  # needed is a set lookup instead of a walk of every definition per module,
  # which took 13 of the 52 seconds of a Logger application's capture. A
  # call or function reference contributes its owner as written and its
  # arguments are walked; a struct or an atom naming an Elixir module
  # contributes the name without the Elixir. prefix, and its contents are
  # not walked.
  defp module_references(definitions),
    do: Enum.reduce(definitions, MapSet.new(), &referenced_modules(&1.implementation, &2))

  defp referenced_modules(%{kind: kind, module: owner} = value, names) when kind in ["call", "function_ref"],
    do: referenced_modules(Map.values(value), MapSet.put(names, owner))

  defp referenced_modules(%{kind: "struct", module: "Elixir." <> owner}, names), do: MapSet.put(names, owner)
  defp referenced_modules(%{kind: "atom", value: "Elixir." <> owner}, names), do: MapSet.put(names, owner)
  defp referenced_modules(value, names) when is_map(value), do: referenced_modules(Map.values(value), names)
  defp referenced_modules(value, names) when is_list(value), do: Enum.reduce(value, names, &referenced_modules/2)
  defp referenced_modules(_value, names), do: names

  defp with_macro_origins(definition, %{original_macro_origins: origins}, function) when is_map(origins) do
    entries =
      Map.new(Map.get(origins, function, %{}), fn {{module, name, arity}, count} ->
        {Exception.format_mfa(module, name, arity), count}
      end)

    Map.put(definition, :original_macro_expansions, entries)
  end

  defp with_macro_origins(definition, %{erlang_natives: _}, _function),
    do: Map.put(definition, :original_macro_expansions, %{})

  defp with_macro_origins(definition, _info, _function), do: definition

  defp library_definitions(source, modules) do
    libraries = [
      {Map, [{"Map", "update", 4}], [{:update, 4}], false},
      {Map, [{"Map", "update!", 3}], [{:update!, 3}], false},
      {Map, [{"Map", "fetch!", 2}, {"Map", "update!", 3}], [{:fetch!, 2}], false},
      {Map, [{"Map", "new", 1}], [{:new, 1}], false},
      {Map, [{"Map", "get", 2}, {"Map", "get", 3}], [{:get, 3}], true}
    ]

    # A module that ExNative's own standard library provides is never
    # captured: ours serves the program instead.
    provided = Stdlib.provided()

    for {library, references, required, adapter_fallback?} <- libraries,
        not Map.has_key?(modules, library),
        library not in provided,
        Enum.any?(references, fn {module, name, arity} ->
          Enum.any?(source, &function_reference?(&1.implementation, module, name, arity))
        end),
        key <- required,
        {:ok, file, info} <- [Capture.installed_function(library, key)],
        definition <- module_definitions(%{library => info}, file) do
      definition = Map.put(definition, :provenance, "library:" <> definition.module)
      if adapter_fallback?, do: Map.put(definition, :adapter_fallback, true), else: definition
    end
  end

  # What decision 0010 counts as original code: a definition compiled from a
  # captured or translated library module, or one that a macro from Elixir's
  # own library injected into another module, which keeps that macro's
  # module as its quote context.
  defp with_provenance(definition, info, meta) do
    cond do
      Map.get(info, :library) ->
        Map.put(definition, :provenance, "library:" <> definition.module)

      is_atom(meta[:context]) and meta[:context] in Application.spec(:elixir, :modules) ->
        Map.put(definition, :provenance, "injected:" <> module_name(meta[:context]))

      true ->
        definition
    end
  end

  defp function_reference?(%{kind: "call", module: owner, name: called, args: args}, module, name, arity)
       when owner == module and called == name and length(args) == arity, do: true

  defp function_reference?(%{kind: "function_ref", module: owner, name: called, arity: width}, module, name, arity)
       when owner == module and called == name and width == arity, do: true

  defp function_reference?(value, module, name, arity) when is_map(value),
    do: function_reference?(Map.values(value), module, name, arity)

  defp function_reference?(value, module, name, arity) when is_list(value),
    do: Enum.any?(value, &function_reference?(&1, module, name, arity))

  defp function_reference?(_value, _module, _name, _arity), do: false

  defp direct_float_frame(%{kind: "direct", body: %{span: span}}, {kind, {file, line}}) do
    if {file, line} == {Path.expand(span.file), span.line}, do: Atom.to_string(kind)
  end

  defp direct_float_frame(_body, _location), do: nil

  defp annotate_receive_timeout(
         %{kind: "direct", body: %{node: %{kind: "receive"} = receive_node} = body} = implementation,
         {path, line}, file
       ) do
    if path == Path.expand(file) do
      node = Map.put(receive_node, :beam_timeout_span, span(file, [line: line], nil))
      %{implementation | body: %{body | node: node}}
    else
      implementation
    end
  end

  defp annotate_receive_timeout(body, _location, _file), do: body

  defp annotate_with_frames(body, []), do: {body, MapSet.new()}

  defp annotate_with_frames(body, frames) do
    nodes = body |> with_nodes() |> Enum.group_by(&elem(&1, 0), fn {_, id, signature} -> {id, signature} end)
    unique =
      frames
      |> Enum.group_by(& &1.location)
      |> Enum.flat_map(fn {location, candidates} ->
        match_with_frames(Map.get(nodes, location, []), candidates)
      end)
      |> Map.new()

    helpers = MapSet.new(Map.values(unique), &{&1.name, &1.arity})
    {attach_with_frames(body, unique), helpers}
  end

  defp with_nodes(value) when is_map(value) do
    nested = value |> Map.values() |> Enum.flat_map(&with_nodes/1)
    case value do
      %{id: id, span: span, node: %{kind: "with", otherwise: clauses}} when is_list(clauses) ->
        [{{Path.expand(span.file), span.line}, id, with_clause_signature(clauses)} | nested]
      _ -> nested
    end
  end

  defp with_nodes(items) when is_list(items), do: Enum.flat_map(items, &with_nodes/1)
  defp with_nodes(_value), do: []

  defp with_clause_signature([
         %{patterns: [%{node: pattern}], guards: [], body: %{node: %{kind: "atom", value: result}}}
       ]) do
    case pattern do
      %{kind: "literal", value: %{node: %{kind: "atom", value: atom}}} -> {{:literal, atom}, result}
      %{kind: "pin"} -> {:pin, result}
      _ -> nil
    end
  end

  defp with_clause_signature(_clauses), do: nil

  defp match_with_frames([{id, _signature}], [frame]), do: [{id, frame}]

  # Each member of a same-line group needs a unique source and BEAM signature.
  defp match_with_frames(nodes, candidates) when length(nodes) == length(candidates) do
    sources = Map.new(nodes, fn {id, signature} -> {signature, id} end)
    compiled = Map.new(candidates, &{&1.signature, &1})

    if map_size(sources) == length(nodes) and map_size(compiled) == length(candidates) and
         Enum.all?(sources, fn {signature, _} -> signature != nil and Map.has_key?(compiled, signature) end) do
      Enum.map(sources, fn {signature, id} -> {id, Map.fetch!(compiled, signature)} end)
    else
      []
    end
  end

  defp match_with_frames(_nodes, _candidates), do: []

  defp attach_with_frames(value, frames) when is_map(value) do
    value = Map.new(value, fn {key, child} -> {key, attach_with_frames(child, frames)} end)
    with %{id: id, node: %{kind: "with", otherwise: clauses} = node} when is_list(clauses) <- value,
         {:ok, frame} <- Map.fetch(frames, id) do
      %{value | node: Map.put(node, :failure_frame, Map.take(frame, [:name, :arity, :caller]))}
    else
      _ -> value
    end
  end

  defp attach_with_frames(items, frames) when is_list(items),
    do: Enum.map(items, &attach_with_frames(&1, frames))
  defp attach_with_frames(value, _frames), do: value

  defp prepare_struct_calls(clauses, current, modules) do
    Enum.map(clauses, fn {meta, params, guards, body} ->
      body =
        Macro.traverse(
          body,
          %{},
          fn node, literals -> {prepare_struct_call(node, current, modules), literals} end,
          &prepare_map_update_keys/2
        )
        |> elem(0)

      {meta, params, guards, body}
    end)
  end

  defp prepare_struct_call(node, current, modules) do
    case node do
      {{:., _, [Kernel, :struct]}, meta, [module]} = call when is_atom(module) ->
        default_struct(call, module, meta, modules)

      {{:., dot, [Map, :from_struct]}, meta, [module]} = call when is_atom(module) ->
        case Map.get(modules, Map) do
          info when is_nil(info) or is_map_key(info, :stdlib) ->
            case default_struct(nil, module, meta, modules) do
              nil -> call
              struct -> {{:., dot, [Map, :from_struct]}, meta, [struct]}
            end

          _local_override ->
            call
        end

      # `raise Module, key: value` calls Module.exception/1 with a literal
      # keyword list, which defexception's exception/1 passes to
      # Kernel.struct!/2.
      {{:., _, [module, :exception]}, meta, [fields]} = call when is_atom(module) and is_list(fields) ->
        literal_exception(call, module, fields, meta, modules)

      {:exception, meta, [fields]} = call when is_list(fields) ->
        literal_exception(call, current, fields, meta, modules)

      {{:., _, [Kernel, :struct!]}, meta, [module, fields]} = call when is_atom(module) and is_list(fields) ->
        literal_struct(call, module, fields, meta, modules)

      node ->
        node
    end
  end

  defp default_struct(fallback, module, meta, modules) do
    case Capture.static_struct(module, modules) do
      {:ok, fields, declared} ->
        {:%, Keyword.put(meta, :exnative_struct_fields, declared), [module, {:%{}, [], fields}]}

      :unavailable ->
        fallback
    end
  end

  # Expanded variable versions identify immutable bindings, including
  # rebindings of the same source name. The postorder walk sees a binding
  # before uses in subsequent expressions and never evaluates user code.
  defp prepare_map_update_keys(
         {:=, _, [{name, meta, context}, value]} = assignment, literals
       )
       when is_atom(name) and is_list(meta) and is_atom(context) do
    case {meta[:version], map_update_literal(value, literals)} do
      {version, {:literal, literal}} when is_integer(version) ->
        {assignment, Map.put(literals, version, literal)}

      _ ->
        {assignment, literals}
    end
  end

  defp prepare_map_update_keys({:%{}, meta, [{:|, _, [_, [_, _ | _] = entries]}]} = map, literals) do
    order = map_update_order(entries, literals)
    {put_elem(map, 1, Keyword.put(meta, :exnative_update_order, order)), literals}
  end

  defp prepare_map_update_keys(node, literals), do: {node, literals}

  # RuntimeError and ArgumentError keep their native raises: the raise
  # recognizer below and the ArgumentError.exception/1 adapter.
  defp literal_exception(call, module, _fields, _meta, _modules) when module in [RuntimeError, ArgumentError],
    do: call

  defp literal_exception(call, module, fields, meta, modules) do
    if Capture.default_exception?(module, modules),
      do: literal_struct(call, module, fields, meta, modules),
      else: call
  end

  # Kernel.struct!(Module, [key: value, ...]) with distinct known keys that
  # include every enforced key builds exactly %Module{key: value, ...}: the
  # struct's __struct__/1 replaces each given field of its defaults and
  # nothing raises. Elixir writes such a literal with the defaults of the
  # fields not given, then the given fields in their written order, which is
  # the order their values evaluate in.
  defp literal_struct(call, module, fields, meta, modules) do
    with true <- Keyword.keyword?(fields),
         keys = Keyword.keys(fields),
         true <- length(Enum.uniq(keys)) == length(keys),
         {:ok, defaults, declared, enforced} <- Capture.literal_struct(module, modules),
         true <- Enum.all?(keys, &Keyword.has_key?(defaults, &1)),
         true <- Enum.all?(enforced, &(&1 in keys)) do
      missing = for {key, _value} = default <- defaults, key not in keys, do: default
      {:%, Keyword.put(meta, :exnative_struct_fields, declared), [module, {:%{}, [], missing ++ fields}]}
    else
      _ -> call
    end
  end

  defp specs(typespecs, file) do
    for {:attribute, location, :spec, {id, clauses}} <- typespecs, into: %{} do
      origin = span(file, [line: :erl_anno.line(location)], nil)
      {id, Enum.map(clauses, &signature(&1, origin))}
    end
  end

  defp signature({:type, _, :fun, [{:type, _, :product, args}, result]}, origin) do
    %{kind: "signature", span: origin, arguments: Enum.map(args, &spec_type/1), result: spec_type(result)}
  end

  defp signature(_form, origin) do
    %{kind: "unsupported", span: origin, description: "bounded or unsupported function signature"}
  end

  defp spec_type({:type, _, name, []})
       when name in [
              :atom,
              :binary,
              :float,
              :integer,
              :non_neg_integer,
              :pos_integer,
              :neg_integer,
              :number,
              :no_return
            ],
    do: %{kind: Atom.to_string(name)}

  defp spec_type({:type, _, :module, []}), do: %{kind: "atom"}

  defp spec_type({:type, _, name, []}) when name in [:any, :term, :dynamic],
    do: %{kind: "any"}

  defp spec_type({:remote_type, _, [{:atom, _, String}, {:atom, _, :t}, []]}),
    do: %{kind: "binary"}

  defp spec_type({:type, _, :tuple, fields}) when is_list(fields),
    do: %{kind: "tuple", fields: Enum.map(fields, &spec_type/1)}

  defp spec_type({:type, _, :list, [element]}),
    do: %{kind: "list", element: spec_type(element)}

  defp spec_type({:type, _, :map, :any}), do: %{kind: "any_map"}
  defp spec_type({:type, _, :map, []}), do: %{kind: "empty_map"}

  defp spec_type({:type, _, :map, [{:type, _, :map_field_assoc, [key, value]}]}),
    do: %{kind: "map", key: spec_type(key), value: spec_type(value)}

  defp spec_type({:type, _, :map, [_ | _]}), do: unsupported("multiple or required map fields")

  defp spec_type({:type, _, :union, members}),
    do: %{kind: "union", members: Enum.map(members, &spec_type/1)}

  defp spec_type({:type, _, name, _}), do: unsupported("#{name}()")
  defp spec_type({:user_type, _, name, args}), do: unsupported("#{name}/#{length(args)}")
  defp spec_type({:remote_type, _, [{:atom, _, module}, {:atom, _, name}, args]}),
    do: unsupported("#{module_name(module)}.#{name}/#{length(args)}")
  defp spec_type({:atom, _, value}), do: unsupported(inspect(value))
  defp spec_type({:integer, _, value}), do: unsupported(Integer.to_string(value))
  defp spec_type(_type), do: unsupported("typespec expression")

  defp implementation([{_meta, params, [], body}] = clauses, id, file, origin, heads?) do
    bindings = Enum.map(params, &parameter/1)

    if Enum.all?(bindings, &is_integer/1) and length(Enum.uniq(bindings)) == length(bindings) do
      %{kind: "direct", params: bindings, body: expression(body, id, file, origin)}
    else
      clause_implementation(clauses, id, file, origin, heads?)
    end
  end

  defp implementation(clauses, id, file, origin, heads?),
    do: clause_implementation(clauses, id, file, origin, heads?)

  defp clause_implementation(clauses, id, file, origin, heads?) do
    %{
      kind: "clauses",
      clauses: Enum.with_index(clauses, fn {meta, params, guards, body}, index ->
        clause(params, guards, body, "#{id}.clause.#{index}", file, span(file, meta, origin))
        |> Map.put(:head, if(heads?, do: clause_head(params, guards)))
      end)
    }
  end

  defp clause_head(params, guards) do
    %{patterns: Enum.map(params, &Macro.to_string/1), guards: Enum.map(guards, &guard_head(&1, 0))}
  end

  defp guard_head({{:., _, [:erlang, operation]}, _, [left, right]}, parent)
       when operation in [:andalso, :orelse] do
    # Clause blame groups boolean branches by precedence and formats each check on its own.
    operator = if operation == :andalso, do: :and, else: :or
    {_, precedence} = Code.Identifier.binary_op(operator)

    %{
      kind: "boolean",
      operator: Atom.to_string(operator),
      parenthesized: precedence < parent,
      left: guard_head(left, precedence),
      right: guard_head(right, precedence)
    }
  end

  defp guard_head(leaf, _parent), do: %{kind: "check", text: guard_text(leaf)}

  defp guard_text(guard) do
    guard
    |> Macro.prewalk(fn
      {{:., _, [:erlang, :andalso]}, meta, args} -> {:and, meta, args}
      {{:., _, [:erlang, :orelse]}, meta, args} -> {:or, meta, args}
      {{:., _, [module, function]}, meta, args} = call ->
        case :elixir_rewrite.erl_to_ex(module, function, args) do
          {Kernel, name, arguments, _} -> {name, meta, arguments}
          _ -> call
        end

      node -> node
    end)
    |> Macro.to_string()
  end

  defp parameter({name, meta, context}) when is_atom(name) and is_atom(context), do: meta[:version]
  defp parameter(_), do: nil

  defp expression(value, id, file, fallback) do
    meta =
      case value do
        {_, meta, _} when is_list(meta) -> meta
        _ -> []
      end

    origin = span(file, meta, fallback)
    %{id: id, span: origin, node: node(value, id, file, origin)}
  end

  # Variables come first: with, for, case, cond, receive, try and super are
  # also valid variable names, and a variable carries an atom context.
  defp node({:__STACKTRACE__, _, _}, _id, _file, _origin), do: %{kind: "stacktrace"}

  defp node({name, meta, context}, _id, _file, _origin)
       when is_atom(name) and is_atom(context) do
    case meta[:version] do
      version when is_integer(version) -> %{kind: "variable", version: version}
      _ -> unsupported("unresolved variable #{name}")
    end
  end

  # Translated Erlang marks its local calls, because an Erlang function may
  # be named like an Elixir special form, such as uri_string:unquote/1.
  defp node({name, [{:erlang_local, true} | _], args}, id, file, origin)
       when is_atom(name) and is_list(args) do
    call(nil, name, args, id, file, origin)
  end

  defp node({:__block__, _, items}, id, file, origin) do
    %{kind: "block", items: children(items, id, file, origin)}
  end

  defp node({:=, _, [left, right]}, id, file, origin) do
    %{
      kind: "assignment",
      pattern: pattern(left, id <> ".pattern", file, origin),
      value: expression(right, id <> ".value", file, origin)
    }
  end

  defp node({:case, _, [subject, [do: clauses]]}, id, file, origin) do
    %{
      kind: "case",
      subject: expression(subject, id <> ".subject", file, origin),
      clauses: Enum.with_index(clauses, &case_clause(&1, "#{id}.clause.#{&2}", file, origin))
    }
  end

  defp node({:receive, _, [options]}, id, file, origin) do
    # `receive after: (timeout -> body)`, as in Process.sleep/1, has no :do.
    clauses =
      case Keyword.get(options, :do, {:__block__, [], []}) do
        {:__block__, _, []} -> []
        [] -> []
        clauses -> Enum.with_index(clauses, &case_clause(&1, "#{id}.clause.#{&2}", file, origin))
      end

    timeout =
      case Keyword.fetch(options, :after) do
        {:ok, [{:->, meta, [[duration], body]}]} ->
          origin = span(file, meta, origin)
          [expression(duration, id <> ".timeout", file, origin),
           expression(body, id <> ".after", file, origin)]

        :error ->
          nil
      end

    %{kind: "receive", clauses: clauses, timeout: timeout}
  end

  defp node({:cond, _, [[do: clauses]]}, id, file, origin) do
    entries = Enum.with_index(clauses, fn {:->, meta, [[condition], body]}, index ->
      origin = span(file, meta, origin)
      [
        expression(condition, "#{id}.clause.#{index}.condition", file, origin),
        expression(body, "#{id}.clause.#{index}.body", file, origin)
      ]
    end)
    %{kind: "cond", entries: entries}
  end

  defp node({:with, _, args}, id, file, origin) do
    {options, steps} = List.pop_at(args, -1)
    otherwise = case Keyword.fetch(options, :else) do
      {:ok, clauses} -> Enum.with_index(clauses, &case_clause(&1, "#{id}.else.#{&2}", file, origin))
      :error -> nil
    end

    %{
      kind: "with",
      steps: Enum.with_index(steps, &with_step(&1, "#{id}.step.#{&2}", file, origin)),
      success: expression(Keyword.fetch!(options, :do), id <> ".do", file, origin),
      otherwise: otherwise
    }
  end

  defp node({:try, _, [options]}, id, file, origin) do
    if Keyword.drop(options, [:do, :after, :else, :rescue, :catch]) == [] do
      success =
        case Keyword.fetch(options, :else) do
          {:ok, clauses} -> Enum.with_index(clauses, &case_clause(&1, "#{id}.else.#{&2}", file, origin))
          :error -> nil
        end

      cleanup =
        case Keyword.fetch(options, :after) do
          {:ok, cleanup} -> expression(cleanup, id <> ".after", file, origin)
          :error -> nil
        end

      rescues = Enum.with_index(Keyword.get(options, :rescue, []),
        &rescue_clause(&1, "#{id}.rescue.#{&2}", file, origin))
      catches = Enum.with_index(Keyword.get(options, :catch, []),
        &catch_clause(&1, "#{id}.catch.#{&2}", file, origin))

      cond do
        Enum.any?(rescues, &is_nil/1) ->
          unsupported("rescue clause")

        Enum.any?(catches, &is_nil/1) ->
          unsupported("catch clauses require a reason or a kind and reason")

        true ->
          catches_by_kind = catches |> Enum.concat() |> Enum.group_by(&elem(&1, 0), &elem(&1, 1))
          %{kind: "try", body: expression(Keyword.fetch!(options, :do), id <> ".do", file, origin),
            success: success, cleanup: cleanup, rescues: rescues,
            catches: Map.get(catches_by_kind, :throw, []), exits: Map.get(catches_by_kind, :exit, []),
            errors: Map.get(catches_by_kind, :error, [])}
      end
    else
      unsupported("try options")
    end
  end

  defp node({:for, _, args}, id, file, origin) do
    {options, steps} = List.pop_at(args, -1)

    if result = for_result(options, id, file, origin) do
      %{
        kind: "for",
        steps: Enum.with_index(steps, &for_step(&1, "#{id}.step.#{&2}", file, origin)),
        result: result,
        list_result: Keyword.get(options, :into) == []
      }
    else
      unsupported("comprehension collection options")
    end
  end

  defp node({:fn, meta, clauses}, id, file, origin) do
    clauses = Enum.with_index(clauses, fn {:->, meta, [head, body]}, index ->
      origin = span(file, meta, origin)
      {patterns, guards} = case head do
        [{:when, _, args}] ->
          {guard, patterns} = List.pop_at(args, -1)
          {patterns, guard_alternatives(guard)}

        patterns ->
          {patterns, []}
      end

      clause(patterns, guards, body, "#{id}.clause.#{index}", file, origin)
    end)

    %{kind: "anonymous", clauses: clauses, origin_site: meta[:exnative_origin_site]}
  end

  defp node({:&, _, [{:/, _, [{name, _, context}, arity]}]}, _id, _file, _origin)
       when is_atom(name) and is_atom(context) and is_integer(arity) do
    %{kind: "function_ref", module: nil, name: Atom.to_string(name), arity: arity}
  end

  defp node({:&, _, [{:/, _, [{{:., _, [module, name]}, _, []}, arity]}]}, _id, _file, _origin)
       when is_atom(module) and is_atom(name) and is_integer(arity) do
    inspected = "&#{Macro.inspect_atom(:literal, module)}.#{Macro.inspect_atom(:remote_call, name)}/#{arity}"
    %{kind: "function_ref", module: module_name(module), name: Atom.to_string(name), arity: arity,
      module_atom: Atom.to_string(module), inspected: inspected}
  end

  defp node({{:., _, [callee]}, _, args}, id, file, origin) when is_list(args) do
    %{kind: "invoke", callee: expression(callee, id <> ".callee", file, origin),
      args: children(args, id, file, origin)}
  end

  defp node({{:., _, [:lists, :map]}, _, [
             {:&, _, [{:/, _, [{{:., _, [:erlang, :binary_to_atom]}, _, []}, 1]}]},
             {{:., _, [String, :split]}, _, [value]}
           ]}, id, file, origin) do
    %{kind: "atom_words", value: expression(value, id <> ".words", file, origin)}
  end

  # quote expands to a call of elixir_quote:validate_quote/1, which returns
  # its argument unchanged and exists only for Elixir's type checker.
  defp node({{:., _, [:elixir_quote, :validate_quote]}, _, [quoted]}, id, file, origin),
    do: node(quoted, id, file, origin)

  defp node({{:., _, [:erlang, :error]}, _, [{{:., _, [module, name]}, _, [message]} | rest]},
         id, file, origin)
       when {module, name} in [{RuntimeError, :exception}, {Kernel.Utils, :raise}]
       and length(rest) in [0, 2] do
    message =
      case {module, message} do
        {RuntimeError, [message: text]} -> text
        {RuntimeError, []} -> "runtime error"
        _ -> message
      end

    %{
      kind: "raise",
      message: expression(message, id <> ".message", file, origin),
      error_info: length(rest) == 2
    }
  end

  # Module.__info__/1 is generated by Elixir's compiler, so it has no source
  # to translate. For a literal module and :functions or :macros it is a
  # constant of the build: the list that the module the program uses
  # returns, which is ExNative's own module where the standard library
  # provides one. Erlang modules have no __info__/1, and other keys stay
  # calls.
  defp node({{:., _, [module, :__info__]}, _, [key]}, id, file, origin)
       when is_atom(module) and key in [:functions, :macros] do
    used = Stdlib.own(module) || module

    if Code.ensure_loaded?(used) and function_exported?(used, :__info__, 1) do
      node(used.__info__(key), id, file, origin)
    else
      call(module_name(module), :__info__, [key], id, file, origin)
    end
  end

  defp node({{:., _, [module, name]}, _, args}, id, file, origin)
       when is_atom(module) and is_atom(name) and is_list(args) do
    call(module_name(module), name, args, id, file, origin)
  end

  defp node({{:., _, [receiver, name]}, meta, args}, id, file, origin)
       when is_atom(name) and is_list(args) do
    if args == [] and meta[:no_parens] do
      %{kind: "field", receiver: expression(receiver, id <> ".receiver", file, origin), name: Atom.to_string(name)}
    else
      %{
        kind: "dynamic_call",
        receiver: expression(receiver, id <> ".receiver", file, origin),
        name: Atom.to_string(name),
        arity: length(args),
        args: children(args, id, file, origin)
      }
    end
  end

  defp node({:super, meta, args}, id, file, origin) do
    case meta[:super] do
      {visibility, name} when visibility in [:def, :defp] and is_atom(name) ->
        call(nil, name, args, id, file, origin)

      _ ->
        unsupported("unresolved super call")
    end
  end

  defp node({:{}, _, items}, id, file, origin) do
    %{kind: "tuple", items: children(items, id, file, origin)}
  end

  defp node({:<<>>, _, segments}, id, file, origin) do
    parts = Enum.map(segments, &literal_bit_part/1)

    if Enum.all?(parts, &is_bitstring/1) do
      node(:erlang.list_to_bitstring(parts), id, file, origin)
    else
      %{kind: "bit_build", segments: Enum.with_index(Enum.zip(segments, parts), fn {segment, literal}, index ->
        bit_build_segment(segment, literal, "#{id}.#{index}", file, origin)
      end)}
    end
  end

  defp node({:%, meta, [module, {:%{}, _, fields}]}, id, file, origin) when is_atom(module) do
    if Keyword.keyword?(fields) do
      entries =
        Enum.with_index(fields, fn {key, value}, index ->
          [Atom.to_string(key), expression(value, "#{id}.#{index}", file, origin)]
        end)

      declared =
        Keyword.get_lazy(meta, :exnative_struct_fields, fn ->
          if function_exported?(module, :__info__, 1) do
            Enum.map(module.__info__(:struct) || [], & &1.field)
          else
            []
          end
        end)

      node = %{kind: "struct", module: Atom.to_string(module), fields: entries, declared: Enum.map(declared, &Atom.to_string/1)}

      if inspection = default_struct_inspection(module, declared) do
        Map.put(node, :inspection, inspection)
      else
        node
      end
    else
      unsupported("struct update")
    end
  end

  defp node({:%{}, _, [__struct__: Regex, re_pattern: pattern, source: source, opts: opts]} = value,
         id, file, origin) when is_binary(source) and is_list(opts) do
    case regex_encoding(pattern, source) do
      nil ->
        {:%{}, _, items} = value
        map_node(items, id, file, origin)

      encoding ->
        options = Enum.map(opts, &regex_option/1)

        if Enum.any?(options, &is_nil/1) do
          unsupported("regex literal option")
        else
          program = %{id: id <> ".re_pattern", span: origin,
            node: %{kind: "regex_program", source: Base.encode16(source, case: :lower),
              options: Enum.reject(options, &(&1 == "export")), exported: encoding == :exported}}

          fields = [
            ["re_pattern", program],
            ["source", expression(source, id <> ".source", file, origin)],
            ["opts", expression(opts, id <> ".opts", file, origin)]
          ]

          %{kind: "struct", module: Atom.to_string(Regex), fields: fields,
            declared: ["re_pattern", "source", "opts"]}
        end
    end
  end

  defp node({:%{}, _, [{:|, _, [map, [{key, value}]]}]}, id, file, origin) do
    %{kind: "map_update",
      map: expression(map, "#{id}.map", file, origin),
      key: expression(key, "#{id}.key", file, origin),
      value: expression(value, "#{id}.value", file, origin)}
  end

  defp node({:%{}, meta, [{:|, _, [map, [_, _ | _] = entries]}]}, id, file, origin) do
    %{kind: "map_update_batch",
      map: expression(map, "#{id}.map", file, origin),
      entries: map_entries(entries, id, file, origin),
      order: Keyword.get_lazy(meta, :exnative_update_order, fn -> map_update_order(entries, %{}) end)}
  end

  defp node({:%{}, _, items}, id, file, origin), do: map_node(items, id, file, origin)

  defp node({name, _, args}, id, file, origin) when is_atom(name) and is_list(args) do
    if Macro.special_form?(name, length(args)) do
      unsupported("special form #{name}/#{length(args)}")
    else
      call(nil, name, args, id, file, origin)
    end
  end

  defp node(value, _id, _file, _origin) when is_atom(value) do
    name = Atom.to_string(value)
    encoded = %{kind: "atom", value: name}
    encoded = if color = @ansi_fragments[value], do: Map.put(encoded, :ansi, color), else: encoded

    if Regex.match?(~r/\A[a-z_][a-zA-Z0-9_]*\z/, name) do
      encoded
    else
      Map.put(encoded, :inspected, Macro.inspect_atom(:literal, value))
    end
  end

  defp node(value, _id, _file, _origin) when is_integer(value) do
    %{kind: "integer", decimal: Integer.to_string(value)}
  end

  defp node(value, _id, _file, _origin) when is_float(value) do
    %{kind: "float", bits: Base.encode16(<<value::float>>, case: :lower)}
  end

  defp node(value, _id, _file, _origin) when is_binary(value) do
    %{kind: "binary", hex: Base.encode16(value, case: :lower)}
  end

  defp node(value, _id, _file, _origin) when is_bitstring(value) do
    count = bit_size(value)
    padding = rem(8 - rem(count, 8), 8)
    %{kind: "bitstring", bit_length: count, hex: Base.encode16(<<value::bitstring, 0::size(padding)>>, case: :lower)}
  end

  defp node(value, id, file, origin) when is_list(value) do
    {items, tail} = list_parts(value, [])
    tail = if tail == [], do: nil, else: expression(tail, id <> ".tail", file, origin)
    %{kind: "list", items: children(items, id, file, origin), tail: tail}
  end

  defp node(value, id, file, origin) when is_tuple(value) do
    %{kind: "tuple", items: children(Tuple.to_list(value), id, file, origin)}
  end

  defp node(_value, _id, _file, _origin), do: unsupported("unsupported expanded expression")

  defp map_node(items, id, file, origin) do
    if Enum.all?(items, &match?({_, _}, &1)) do
      %{kind: "map", entries: map_entries(items, id, file, origin)}
    else
      unsupported("map update")
    end
  end

  defp map_entries(entries, id, file, origin) do
    Enum.with_index(entries, fn {key, value}, index ->
      [expression(key, "#{id}.#{index}.key", file, origin),
       expression(value, "#{id}.#{index}.value", file, origin)]
    end)
  end

  # BEAM evaluates the operands in written order. It checks each consecutive
  # run of literal keys in exact term order, with dynamic keys between runs.
  defp map_update_order(entries, literals) do
    entries
    |> Enum.with_index(fn {key, _}, index -> {map_update_literal(key, literals), index} end)
    |> Enum.chunk_by(fn {key, _} -> key != :dynamic end)
    |> Enum.flat_map(fn
      [{{:literal, _}, _} | _] = run ->
        Enum.sort(run, fn {{:literal, a}, _}, {{:literal, b}, _} -> :erts_internal.cmp_term(a, b) <= 0 end)
      run -> run
    end)
    |> Enum.map(&elem(&1, 1))
  end

  defp map_update_literal(key, _literals) when is_atom(key) or is_number(key) or is_bitstring(key),
    do: {:literal, key}

  defp map_update_literal({name, meta, context}, literals)
       when is_atom(name) and is_list(meta) and is_atom(context) do
    case Map.fetch(literals, meta[:version]) do
      {:ok, literal} -> {:literal, literal}
      :error -> :dynamic
    end
  end

  defp map_update_literal({:<<>>, _, segments}, _literals) do
    parts = Enum.map(segments, &literal_bit_part/1)
    if Enum.all?(parts, &is_bitstring/1), do: {:literal, :erlang.list_to_bitstring(parts)}, else: :dynamic
  end

  defp map_update_literal([], _literals), do: {:literal, []}

  defp map_update_literal(list, literals) when is_list(list) do
    {items, tail} = list_parts(list, [])

    with {:literal, items} <- map_update_literals(items, literals),
         {:literal, tail} <- map_update_literal(tail, literals) do
      {:literal, Enum.reduce(Enum.reverse(items), tail, &[&1 | &2])}
    end
  end

  defp map_update_literal({:{}, _, items}, literals), do: map_update_tuple_literal(items, literals)
  defp map_update_literal({first, second}, literals), do: map_update_tuple_literal([first, second], literals)
  defp map_update_literal(_, _literals), do: :dynamic

  defp map_update_tuple_literal(items, literals) do
    with {:literal, items} <- map_update_literals(items, literals),
      do: {:literal, List.to_tuple(items)}
  end

  defp map_update_literals(items, literals) do
    items = Enum.map(items, &map_update_literal(&1, literals))

    if :dynamic in items,
      do: :dynamic,
      else: {:literal, Enum.map(items, &elem(&1, 1))}
  end

  defp regex_encoding({:{}, _, [:re_exported_pattern, version, source, _, data]}, source)
       when is_binary(version) and is_binary(data), do: :exported

  defp regex_encoding({{:., _, [:re, :import]}, _, [pattern]}, source) do
    if regex_encoding(pattern, source) == :exported, do: :imported
  end

  defp regex_encoding(_pattern, _source), do: nil

  defp regex_option({:newline, :anycrlf}), do: "newline_any_crlf"
  defp regex_option(option)
       when option in [:export, :unicode, :ucp, :caseless, :dotall, :extended, :firstline,
                       :ungreedy, :multiline],
       do: Atom.to_string(option)
  defp regex_option(_option), do: nil

  defp case_clause({:->, meta, [[head], body]}, id, file, fallback) do
    origin = span(file, meta, fallback)
    {pattern, guards} = guarded_pattern(head)
    clause([pattern], guards, body, id, file, origin)
  end

  defp rescue_clause({:->, meta, [[head], body]}, id, file, fallback) do
    origin = span(file, meta, fallback)

    {variable, classes} =
      case head do
        {:in, _, [variable, [_ | _] = classes]} -> {variable, classes}
        variable -> {variable, nil}
      end

    wildcard = match?({:_, _, _}, variable)
    version = if wildcard, do: nil, else: parameter(variable)

    if (wildcard or is_integer(version)) and (is_nil(classes) or Enum.all?(classes, &is_atom/1)) do
      body = expression(body, id <> ".body", file, origin)
      binding = if is_integer(version) and reads_binding?(body, version), do: version, else: nil

      %{
        classes: classes && Enum.map(classes, &module_name/1),
        version: binding,
        body: body
      }
    end
  end

  defp reads_binding?(%{kind: kind, version: version}, version) when kind in ["variable", "pin"], do: true

  defp reads_binding?(term, version) when is_map(term),
    do: term |> Map.values() |> reads_binding?(version)

  defp reads_binding?(items, version) when is_list(items),
    do: Enum.any?(items, &reads_binding?(&1, version))

  defp reads_binding?(_term, _version), do: false

  defp catch_clause({:->, meta, [heads, body]}, id, file, fallback) do
    origin = span(file, meta, fallback)

    {patterns, guards} =
      case heads do
        [{:when, _, parts}] ->
          {guard, patterns} = List.pop_at(parts, -1)
          {patterns, guard_alternatives(guard)}

        patterns ->
          {patterns, []}
      end

    case patterns do
      [reason] ->
        [{:throw, clause([:throw, reason], guards, body, id, file, origin)}]

      [kind, reason] ->
        for category <- [:throw, :exit, :error], not is_atom(kind) or kind == category do
          {category, clause([kind, reason], guards, body, id <> ".#{category}", file, origin)}
        end
      _ -> nil
    end
  end

  defp with_step({:<-, meta, [head, value]}, id, file, fallback) do
    origin = span(file, meta, fallback)
    {pattern, guards} = guarded_pattern(head)
    %{
      kind: "generator",
      pattern: pattern(pattern, id <> ".pattern", file, origin),
      guards: children(guards, id <> ".guard", file, origin),
      value: expression(value, id <> ".value", file, origin)
    }
  end

  defp with_step({:=, meta, _} = value, id, file, fallback) do
    origin = span(file, meta, fallback)
    Map.put(node(value, id, file, origin), :span, origin)
  end

  defp with_step(value, id, file, origin),
    do: %{kind: "effect", value: expression(value, id <> ".effect", file, origin)}

  defp for_step({:<<>>, _, [{:<-, _, _} = value]}, id, file, origin),
    do: Map.put(with_step(value, id, file, origin), :binary, true)
  defp for_step({:<-, _, _} = value, id, file, origin),
    do: Map.put(with_step(value, id, file, origin), :binary, false)
  defp for_step(value, id, file, origin),
    do: %{kind: "filter", value: expression(value, id <> ".filter", file, origin), check_truth: true}

  defp for_result(options, id, file, origin) do
    cond do
      Keyword.has_key?(options, :reduce) and Keyword.drop(options, [:do, :reduce]) == [] ->
        %{
          kind: "reduce",
          initial: expression(Keyword.fetch!(options, :reduce), id <> ".initial", file, origin),
          clauses: Enum.with_index(Keyword.fetch!(options, :do), &case_clause(&1, "#{id}.reduce.#{&2}", file, origin))
        }

      Keyword.drop(options, [:do, :into, :uniq]) == [] ->
        into = Keyword.get(options, :into, [])
        %{
          kind: "collect",
          body: expression(Keyword.fetch!(options, :do), id <> ".body", file, origin),
          into: if(into == [], do: nil, else: expression(into, id <> ".into", file, origin)),
          unique: Keyword.get(options, :uniq, false)
        }

      true ->
        nil
    end
  end

  defp guarded_pattern({:when, _, [pattern, guard]}), do: {pattern, guard_alternatives(guard)}
  defp guarded_pattern(pattern), do: {pattern, []}

  defp guard_alternatives({:when, _, [left, right]}),
    do: guard_alternatives(left) ++ guard_alternatives(right)
  defp guard_alternatives(guard), do: [guard]

  defp clause(patterns, guards, body, id, file, origin) do
    %{
      patterns: Enum.with_index(patterns, &pattern(&1, "#{id}.pattern.#{&2}", file, origin)),
      guards: children(guards, id <> ".guard", file, origin),
      body: expression(body, id <> ".body", file, origin)
    }
  end

  defp pattern(value, id, file, fallback) do
    origin =
      case value do
        {_, meta, _} when is_list(meta) -> span(file, meta, fallback)
        _ -> fallback
      end

    %{span: origin, node: pattern_node(value, id, file, origin)}
  end

  defp pattern_node({:=, _, [left, right]}, id, file, origin) do
    %{kind: "alias", left: pattern(left, id <> ".left", file, origin), right: pattern(right, id <> ".right", file, origin)}
  end

  defp pattern_node({:^, _, [variable]}, _id, _file, _origin) do
    %{kind: "pin", version: parameter(variable)}
  end

  defp pattern_node({:_, _, context}, _id, _file, _origin) when is_atom(context),
    do: %{kind: "wildcard"}

  defp pattern_node({name, _, context} = variable, _id, _file, _origin)
       when is_atom(name) and is_atom(context) do
    %{kind: "variable", version: parameter(variable)}
  end

  defp pattern_node({:{}, _, items}, id, file, origin),
    do: tuple_pattern(items, id, file, origin)

  defp pattern_node({:%{}, _, fields}, id, file, origin),
    do: field_pattern(fields, id, file, origin)

  defp pattern_node({:%, _, [module, {:%{}, _, fields}]}, id, file, origin) when is_atom(module),
    do: field_pattern([{:__struct__, module} | fields], id, file, origin)

  defp pattern_node({:%, _, [module, {:%{}, _, fields}]}, id, file, origin) do
    key = map_key_pattern(:__struct__, id <> ".tag", file, origin)
    tag = pattern(module, id <> ".module", file, origin)
    value = %{span: tag.span, node: %{kind: "atom_only", pattern: tag}}
    fields = field_pattern(fields, id, file, origin)
    %{fields | entries: [[key, value] | fields.entries]}
  end

  defp pattern_node({left, right}, id, file, origin),
    do: tuple_pattern([left, right], id, file, origin)

  defp pattern_node(value, id, file, origin) when is_list(value) do
    {items, tail} = list_parts(value, [])
    tail = if tail == [], do: nil, else: pattern(tail, id <> ".tail", file, origin)
    %{kind: "list", items: Enum.with_index(items, &pattern(&1, "#{id}.#{&2}", file, origin)), tail: tail}
  end

  defp pattern_node(value, id, file, origin)
       when is_atom(value) or is_integer(value) or is_float(value) or is_bitstring(value),
       do: %{kind: "literal", value: expression(value, id <> ".literal", file, origin)}

  defp pattern_node({:<<>>, _, segments}, id, file, origin) do
    %{kind: "segments", segments: Enum.with_index(segments, &bit_pattern(&1, "#{id}.#{&2}", file, origin))}
  end

  defp pattern_node(_value, _id, _file, _origin), do: unsupported("expanded pattern")

  defp tuple_pattern(items, id, file, origin, project \\ &pattern/4) do
    %{kind: "tuple", items: Enum.with_index(items, &project.(&1, "#{id}.#{&2}", file, origin))}
  end

  defp field_pattern(fields, id, file, origin) do
    %{
      kind: "fields",
      entries: Enum.with_index(fields, fn {key, value}, index ->
        [
          map_key_pattern(key, "#{id}.#{index}.key", file, origin),
          pattern(value, "#{id}.#{index}.value", file, origin)
        ]
      end)
    }
  end

  defp map_key_pattern({:<<>>, _, _} = key, id, file, fallback) do
    value = expression(key, id <> ".literal", file, fallback)

    if value.node.kind in ["binary", "bitstring"] do
      %{span: value.span, node: %{kind: "literal", value: value}}
    else
      pattern(key, id, file, fallback)
    end
  end

  defp map_key_pattern({:{}, meta, items}, id, file, fallback) do
    origin = span(file, meta, fallback)
    %{span: origin, node: tuple_pattern(items, id, file, origin, &map_key_pattern/4)}
  end

  defp map_key_pattern({left, right}, id, file, origin) do
    %{span: origin, node: tuple_pattern([left, right], id, file, origin, &map_key_pattern/4)}
  end

  defp map_key_pattern(key, id, file, origin), do: pattern(key, id, file, origin)

  defp bit_pattern({:"::", meta, [bytes, {:binary, _, _}]}, _id, file, fallback)
       when is_binary(bytes) do
    %{kind: "literal_binary", span: span(file, meta, fallback), hex: Base.encode16(bytes, case: :lower)}
  end

  defp bit_pattern({:"::", meta, [value, spec]}, id, file, fallback) do
    origin = span(file, meta, fallback)

    case bit_format(spec) do
      {:ok, %{type: type, size: size} = format} when type in [:binary, :bitstring] ->
        %{
          kind: "slice",
          span: origin,
          size: bit_size_expression(size, id <> ".size", file, origin),
          unit: format.unit || if(type == :binary, do: 8, else: 1),
          pattern: pattern(value, id, file, origin)
        }

      {:ok, %{type: type} = format} when type in [:integer, :float] ->
        numeric_bit_pattern(format, value, id, file, origin)

      {:ok, %{type: encoding, order: order}} when encoding in [:utf8, :utf16, :utf32] ->
        %{
          kind: "unicode",
          span: origin,
          encoding: Atom.to_string(encoding),
          order: Atom.to_string(order),
          pattern: pattern(value, id, file, origin)
        }

      {:error, description} ->
        %{kind: "unsupported", span: origin, description: description}
    end
  end

  defp bit_pattern(_, _id, _file, origin),
    do: %{kind: "unsupported", span: origin, description: "unrecognized bit segment"}

  defp bit_size_expression(nil, _id, _file, _origin), do: nil

  defp bit_size_expression(value, id, file, origin) do
    value = Macro.prewalk(value, fn
      {:^, _, [variable]} -> variable
      other -> other
    end)
    expression(value, id, file, origin)
  end

  defp numeric_bit_pattern(format, value, id, file, origin) do
    entry = %{
      kind: Atom.to_string(format.type),
      span: origin,
      size: numeric_segment_size(format, id, file, origin),
      order: Atom.to_string(format.order),
      pattern: pattern(value, id, file, origin)
    }
    if format.type == :integer, do: Map.put(entry, :signed, format.signed), else: entry
  end

  defp numeric_segment_size(format, id, file, origin) do
    case numeric_bit_width(format) do
      {:ok, width} -> %{kind: "fixed", width: width}
      :dynamic -> %{
        kind: "variable",
        value: bit_size_expression(format.size, id <> ".size", file, origin),
        unit: format.unit || 1
      }
    end
  end

  defp bit_build_segment(segment, literal, id, file, fallback) when is_bitstring(literal) do
    {:"::", meta, _} = segment
    %{kind: "literal", value: expression(literal, id, file, span(file, meta, fallback))}
  end

  defp bit_build_segment({:"::", meta, [value, spec]}, nil, id, file, fallback) do
    origin = span(file, meta, fallback)

    case bit_format(spec) do
      {:ok, %{type: type, order: order} = format} when type in [:integer, :float] ->
        %{
          kind: Atom.to_string(type),
          value: expression(value, id <> ".value", file, origin),
          size: numeric_segment_size(format, id, file, origin),
          order: Atom.to_string(order)
        }

      {:ok, %{type: type, size: size} = format} when type in [:binary, :bitstring] ->
        %{
          kind: "slice",
          value: expression(value, id <> ".value", file, origin),
          size: bit_size_expression(size, id <> ".size", file, origin),
          unit: format.unit || if(type == :binary, do: 8, else: 1)
        }

      {:ok, %{type: type, order: order}} when type in [:utf8, :utf16, :utf32] ->
        %{
          kind: "unicode",
          value: expression(value, id <> ".value", file, origin),
          encoding: Atom.to_string(type),
          order: Atom.to_string(order)
        }

      {:error, description} ->
        %{kind: "unsupported", span: origin, description: description}
    end
  end

  defp bit_build_segment(_, nil, _id, _file, origin),
    do: %{kind: "unsupported", span: origin, description: "unrecognized bit construction segment"}

  defp literal_bit_part({:"::", _, [bytes, {:binary, _, _}]}) when is_binary(bytes),
    do: bytes

  defp literal_bit_part({:"::", _, [value, spec]}) when is_integer(value) do
    with {:ok, %{type: :integer, order: order} = format} <- bit_format(spec),
         {:ok, width} when width <= 64 <- numeric_bit_width(format) do
      case order do
        :big -> <<value::big-size(width)>>
        :little -> <<value::little-size(width)>>
        :native -> nil
      end
    else
      _ -> nil
    end
  end

  defp literal_bit_part(_), do: nil

  defp bit_format(spec) do
    bit_options(spec, %{type: :integer, size: nil, unit: nil, order: :big, signed: false})
  end

  defp numeric_bit_width(format) do
    size = format.size || if(format.type == :float, do: 64, else: 8)

    if is_integer(size) and size >= 0 do
      {:ok, size * (format.unit || 1)}
    else
      :dynamic
    end
  end

  defp bit_options({:-, _, [left, right]}, format) do
    with {:ok, format} <- bit_options(left, format), do: bit_options(right, format)
  end

  defp bit_options({type, _, _}, format) when type in [:integer, :float, :binary, :bitstring, :utf8, :utf16, :utf32],
    do: {:ok, %{format | type: type}}
  defp bit_options({:size, _, [size]}, format),
    do: {:ok, %{format | size: size}}
  defp bit_options({:unit, _, [unit]}, format) when is_integer(unit) and unit > 0,
    do: {:ok, %{format | unit: unit}}
  defp bit_options({order, _, _}, format) when order in [:big, :little, :native],
    do: {:ok, %{format | order: order}}
  defp bit_options({sign, _, _}, format) when sign in [:signed, :unsigned],
    do: {:ok, %{format | signed: sign == :signed}}
  defp bit_options({name, _, _}, _format) when is_atom(name),
    do: {:error, "bit segment modifier #{name}"}
  defp bit_options(_, _format), do: {:error, "unrecognized bit segment modifier"}

  defp list_parts([{:|, _, [head, tail]}], acc), do: {Enum.reverse([head | acc]), tail}
  defp list_parts([head | tail], acc), do: list_parts(tail, [head | acc])
  defp list_parts(tail, acc), do: {Enum.reverse(acc), tail}

  defp call(module, name, args, id, file, origin) do
    %{kind: "call", module: module, name: Atom.to_string(name), args: children(args, id, file, origin)}
  end

  defp children(items, id, file, origin) do
    Enum.with_index(items, fn item, index -> expression(item, "#{id}.#{index}", file, origin) end)
  end

  defp unsupported(description), do: %{kind: "unsupported", description: description}

  defp module_name(module) do
    module |> Atom.to_string() |> String.replace_prefix("Elixir.", "")
  end

  # A span's file becomes its index in the frame's file table, and unknown
  # end positions are left out.
  defp encode(%{file: file, line: line, column: column, end_line: end_line, end_column: end_column} = span, encoder)
       when map_size(span) == 5 and is_binary(file) do
    files = Process.get(@frame_files)

    index =
      case files do
        %{^file => index} ->
          index

        _ ->
          index = map_size(files)
          Process.put(@frame_files, Map.put(files, file, index))
          index
      end

    compact = %{file: index, line: line, column: column}
    compact = if end_line, do: Map.put(compact, :end_line, end_line), else: compact
    compact = if end_column, do: Map.put(compact, :end_column, end_column), else: compact
    JSON.protocol_encode(compact, encoder)
  end

  defp encode(value, encoder), do: JSON.protocol_encode(value, encoder)

  defp span(file, meta, fallback) do
    line = meta[:line] || (fallback && fallback.line) || 1

    %{
      file: file,
      line: line,
      column: meta[:column] || (fallback && line == fallback.line && fallback.column) || 1,
      end_line: get_in(meta, [:closing, :line]),
      end_column: get_in(meta, [:closing, :column])
    }
  end

  defp diagnostic(diagnostic, file) do
    file = diagnostic.file || file

    {line, column} =
      case diagnostic.position do
        {line, column} when is_integer(line) and line > 0 -> {line, diagnostic_column(column)}
        line when is_integer(line) and line > 0 -> {line, 1}
        _ -> diagnostic_stack_position(diagnostic.stacktrace, file)
      end

    closing =
      case diagnostic.span do
        {end_line, end_column}
        when is_integer(end_line) and is_integer(end_column) and end_column > 0 and
               {end_line, end_column} >= {line, column} ->
          [line: end_line, column: end_column]

        _ -> nil
      end

    %{
      code: "EXN-SOURCE",
      severity: Atom.to_string(diagnostic.severity),
      message: diagnostic.message,
      span: span(file, [line: line, column: column, closing: closing], nil),
      path: []
    }
  end

  defp diagnostic_stack_position(stacktrace, file) do
    source = Path.expand(file)

    Enum.find_value(stacktrace || [], {1, 1}, fn
      {_, _, _, location} ->
        line = location[:line]
        frame_file = location[:file]

        if is_integer(line) and line > 0 and frame_file != nil and Path.expand(frame_file) == source do
          {line, diagnostic_column(location[:column])}
        end

      _ -> nil
    end)
  end

  defp diagnostic_column(column) when is_integer(column) and column > 0, do: column
  defp diagnostic_column(_), do: 1

  defp add_error(diagnostics, error, file) do
    if Enum.any?(diagnostics, &(&1.severity == "error")) do
      diagnostics
    else
      [
        %{
          code: "EXN-SOURCE",
          severity: "error",
          message: Exception.message(error),
          span: span(file, [line: Map.get(error, :line), column: Map.get(error, :column)], nil),
          path: []
        }
        | diagnostics
      ]
    end
  end
end
