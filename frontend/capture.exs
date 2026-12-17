Code.require_file("default_macro_origins.exs", __DIR__)
Code.require_file("original_macro_evidence.exs", __DIR__)
Code.require_file("static_map_paths.exs", __DIR__)
Code.require_file("parser.exs", __DIR__)

defmodule ExNative.Frontend.Capture do
  @moduledoc """
  M0 capture of original tokens and compiler-expanded Elixir definitions.
  """
  alias ExNative.Frontend.OriginalMacroEvidence
  alias ExNative.Frontend.Parser

  def compile(source, file) when is_binary(source) and is_binary(file) do
    {result, diagnostics} =
      Code.with_diagnostics(fn ->
        try do
          quoted = Parser.string_to_quoted!(source, [file: file, columns: true, token_metadata: true], :application)
          {quoted, tagged} = entry_annotations(quoted, file)
          {compilation, entry} = split_script_entry(quoted, file)
          {modules, trace} =
            OriginalMacroEvidence.capture(fn -> Code.compile_quoted(compilation, file) end)
          tagged = resolve_tagged_entry(tagged, modules, file)
          main? = Enum.any?(modules, fn {module, _} -> function_exported?(module, :main, 0) end)
          entry = tagged || if(Path.extname(file) == ".exn" and main?, do: nil, else: entry)
          {:ok, quoted, modules, entry, {trace, compilation, file}}
        rescue
          error -> {:error, error}
        end
      end)

    case result do
      {:ok, quoted, modules, entry, tracing} ->
        {{:ok, %{quoted: quoted, modules: compiled_modules(modules, tracing), script_entry: entry}}, diagnostics}

      {:error, error} ->
        {{:error, error}, diagnostics}
    end
  end

  def compiled_modules(modules, tracing \\ nil) do
    Map.new(modules, fn {module, beam} = compiled ->
      {^module, info} = debug_info!(compiled)

      report =
        case tracing do
          {trace, ast, file} -> OriginalMacroEvidence.definitions(trace, module, beam, ast, file)
          {:project, trace} -> OriginalMacroEvidence.from_project(trace, module, beam, info.file)
          nil -> :unmeasured
        end

      {module, Map.put(info, :original_macro_origins, OriginalMacroEvidence.by_function(report, module))}
    end)
  end

  defp split_script_entry(quoted, file) do
    {metadata, forms} = case quoted do
      {:__block__, metadata, forms} -> {metadata, forms}
      {_, metadata, _} = form -> {metadata, [form]}
      form -> {[], [form]}
    end
    {declarations, statements, executable?} = Enum.reduce(forms, {[], [], false}, fn form, {declarations, statements, executable?} ->
      cond do
        module_declaration?(form) -> {[form | declarations], statements, executable?}
        lexical_directive?(form) -> {[form | declarations], [form | statements], executable?}
        true -> {declarations, [form | statements], true}
      end
    end)
    with true <- Path.extname(file) in [".ex", ".exs", ".exn"],
         true <- executable? do
      declarations = Enum.reverse(declarations)
      statements = Enum.reverse(statements)
      script_compilation(declarations, statements, metadata, file)
    else
      _ -> {quoted, nil}
    end
  end

  defp script_compilation(declarations, [{{:., _, [alias_ast, name]}, _, []}] = statements, metadata, file) do
    module = static_alias(alias_ast)
    if is_atom(module) and not is_nil(module) and Enum.any?(declarations, fn
      {:defmodule, _, [declared, _]} -> static_alias(declared) == module
      _ -> false
    end) do
      {{:__block__, metadata, declarations}, {module, name}}
    else
      script_wrapper(declarations, statements, metadata, file)
    end
  end
  defp script_compilation(declarations, statements, metadata, file), do: script_wrapper(declarations, statements, metadata, file)

  defp script_wrapper(declarations, statements, metadata, file) do
      module = Module.concat([ExNative.Script, "S" <> Base.encode16(:crypto.hash(:sha256, file))])
      wrapper = {:defmodule, metadata, [module, [do: {:def, metadata, [
        {:__exnative_script__, metadata, []}, [do: {:__block__, metadata, statements}]
      ]}]]}
      {{:__block__, metadata, declarations ++ [wrapper]}, {module, :__exnative_script__}}
  end

  defp module_declaration?({kind, _, _}) when kind in [:defmodule, :defprotocol, :defimpl], do: true
  defp module_declaration?(_), do: false
  defp lexical_directive?({kind, _, _}) when kind in [:alias, :import, :require, :use], do: true
  defp lexical_directive?(_), do: false

  defp entry_annotations(quoted, file) do
    if Path.extname(file) == ".exn" do
      {quoted, entries} = Macro.prewalk(quoted, [], fn
        {:defmodule, meta, [alias_ast, [do: body]]}, entries ->
          forms = case body do {:__block__, _, forms} -> forms; form -> [form] end
          {forms, {pending, entries}} = Enum.map_reduce(forms, {nil, entries}, fn
            {:@, tag_meta, [{:entry, _, value}]}, {nil, entries} when value in [nil, [true]] ->
              {nil, {tag_meta, entries}}
            {:def, def_meta, [head, _]} = form, {tag, entries} when not is_nil(tag) ->
              if name = entry_function_name(head) do
                {form, {nil, [{static_alias(alias_ast), name, def_meta[:line]} | entries]}}
              else
                raise SyntaxError, file: file, line: tag[:line], description: "@entry must immediately precede a public zero-arity function"
              end
            form, {nil, entries} -> {form, {nil, entries}}
            _, {tag, _} -> raise SyntaxError, file: file, line: tag[:line], description: "@entry must immediately precede a public zero-arity function"
          end)
          if pending, do: raise(SyntaxError, file: file, line: pending[:line], description: "@entry requires a following public zero-arity function")
          {{:defmodule, meta, [alias_ast, [do: {:__block__, meta, Enum.reject(forms, &is_nil/1)}]]}, entries}
        node, entries -> {node, entries}
      end)
      case entries do
        [] -> {quoted, nil}
        [{module, name, line}] -> {quoted, {module, name, line}}
        _ -> raise SyntaxError, file: file, line: 1, description: "multiple or unresolved @entry functions; use one public zero-arity entry"
      end
    else
      {quoted, nil}
    end
  end

  defp resolve_tagged_entry(nil, _modules, _file), do: nil
  defp resolve_tagged_entry({_alias, name, line}, modules, file) do
    candidates = for {module, bytecode} <- modules,
      function_exported?(module, name, 0),
      {:ok, {^module, [debug_info: {:debug_info_v1, :elixir_erl, {:elixir_v1, info, _}}]}} <- [:beam_lib.chunks(bytecode, [:debug_info])],
      {{^name, 0}, :def, metadata, _} <- [List.keyfind(info.definitions, {name, 0}, 0)],
      metadata[:line] == line,
      do: module
    case candidates do
      [module] -> {module, name}
      _ -> raise SyntaxError, file: file, line: line, description: "@entry must identify one exported zero-arity function at this source location"
    end
  end

  defp entry_function_name({:when, _, [head | _]}), do: entry_function_name(head)
  defp entry_function_name({name, _, args}) when is_atom(name) and (is_list(args) or is_nil(args)) do
    if Enum.all?(args || [], &match?({:\\, _, [_, _]}, &1)), do: name
  end
  defp entry_function_name(_), do: nil

  defp static_alias({:__aliases__, _, parts}) do
    if Enum.all?(parts, &is_atom/1), do: Module.concat(parts)
  end

  defp static_alias(_), do: nil

  def static_struct(module, modules) do
    with %{struct: declared, definitions: definitions} when is_list(declared) <-
           Map.get_lazy(modules, module, fn -> installed_debug_info(module) end),
         {{:__struct__, 0}, :def, meta, [{_, [], [], {:%{}, _, entries}}]} <-
           List.keyfind(definitions, {:__struct__, 0}, 0),
         Kernel <- meta[:context],
         true <- Keyword.keyword?(entries),
         {^module, fields} <- Keyword.pop(entries, :__struct__) do
      {:ok, fields, Enum.map(declared, & &1.field)}
    else
      _ -> :unavailable
    end
  end

  # A defstruct struct's default fields as quoted pairs, its declared fields,
  # and its enforced keys.
  def literal_struct(module, modules) do
    with {:ok, defaults, declared} <- static_struct(module, modules),
         %{struct: info} <- Map.get_lazy(modules, module, fn -> installed_debug_info(module) end) do
      {:ok, defaults, declared, for(%{field: field, required: true} <- info, do: field)}
    else
      _ -> :unavailable
    end
  end

  # Whether exception/1 is the one defexception defines: an optional
  # `exception(msg) when is_binary(msg)` clause, which no list matches, and
  # `exception(args) when is_list(args)` calling Kernel.struct!(module, args).
  # Defining any exception/1 clause replaces both.
  def default_exception?(module, modules) do
    with %{definitions: definitions} <- Map.get_lazy(modules, module, fn -> installed_debug_info(module) end),
         {{:exception, 1}, :def, _meta, clauses} <- List.keyfind(definitions, {:exception, 1}, 0) do
      Enum.any?(clauses, &struct_exception_clause?(&1, module)) and
        Enum.all?(clauses, &(struct_exception_clause?(&1, module) or message_exception_clause?(&1)))
    else
      _ -> false
    end
  end

  defp struct_exception_clause?(
         {_meta, [{name, _, context}], [{{:., _, [:erlang, :is_list]}, _, [{name, _, context}]}],
          {{:., _, [Kernel, :struct!]}, _, [module, {name, _, context}]}},
         module
       )
       when is_atom(name) and is_atom(context),
       do: true

  defp struct_exception_clause?(_clause, _module), do: false

  defp message_exception_clause?(
         {_meta, [{name, _, context}], [{{:., _, [:erlang, :is_binary]}, _, [{name, _, context}]}],
          {:exception, _, [[message: {name, _, context}]]}}
       )
       when is_atom(name) and is_atom(context),
       do: true

  defp message_exception_clause?(_clause), do: false

  def installed_function(module, key) do
    with %{definitions: definitions, relative_file: file} <- installed_debug_info(module),
         {^key, visibility, _, _} = definition <- List.keyfind(definitions, key, 0),
         true <- visibility in [:def, :defp] do
      {:ok, file, %{definitions: [definition], typespecs: [], with_frames: %{}, receive_timeout_frames: %{}, anonymous_origins: %{}}}
    else
      _ -> :unavailable
    end
  end

  defp installed_debug_info(module) do
    with path when is_list(path) <- :code.which(module),
         {:ok, {^module, [debug_info: {:debug_info_v1, :elixir_erl, {:elixir_v1, info, _}}]}} <-
           :beam_lib.chunks(path, [:debug_info]) do
      info
    else
      _ -> nil
    end
  end

  # The Elixir-version-specific boundary. Keep BEAM debug metadata inside this
  # process until it can be normalized into the frontend exchange format.
  defp debug_info!({module, bytecode}) do
    case :beam_lib.chunks(bytecode, [:debug_info]) do
      {:ok, {^module, [debug_info: {:debug_info_v1, :elixir_erl, {:elixir_v1, info, typespecs} = payload}]}} ->
        origins = anonymous_origins(bytecode, info.definitions)
        with_frames = with_frames(bytecode, info.definitions)
        float_frames = direct_float_frames(bytecode, info.definitions)
        receive_timeout_frames = receive_timeout_frames(bytecode, info.definitions)
        {definitions, replay} = prepare_origin_replay(bytecode, payload, origins)
        {module,
         Map.merge(info, %{
           definitions: definitions,
           typespecs: typespecs,
           anonymous_origins: origins,
           origin_replay: replay,
           with_frames: with_frames,
           float_frames: float_frames,
           receive_timeout_frames: receive_timeout_frames
         })}

      _other ->
        raise ArgumentError, "missing supported Elixir debug information for #{inspect(module)}"
    end
  end

  defp prepare_origin_replay(bytecode, {:elixir_v1, info, _} = payload, origins) do
    ambiguous =
      for {parent, frames} <- origins,
          length(frames) > length(Enum.uniq_by(frames, & &1.arity)),
          into: MapSet.new(), do: parent

    if info.compile_opts == [] and MapSet.size(ambiguous) != 0 do
      {definitions, _} = map_origin_sites(info.definitions, 0, fn
        {:fn, meta, clauses}, parent, index ->
          if MapSet.member?(ambiguous, parent) do
            {{:fn, Keyword.put(meta, :exnative_origin_site, index), clauses}, index + 1}
          else
            {{:fn, meta, clauses}, index}
          end
        node, _, index -> {node, index}
      end)
      {definitions, fn -> replay_origins(bytecode, payload, definitions) end}
    else
      {info.definitions, nil}
    end
  end

  defp map_origin_sites(definitions, state, visit) do
    Enum.map_reduce(definitions, state, fn {parent, kind, meta, clauses}, state ->
      {clauses, state} = Enum.map_reduce(clauses, state, fn {meta, params, guards, body}, state ->
        {body, state} = Macro.prewalk(body, state, fn node, state -> visit.(node, parent, state) end)
        {{meta, params, guards, body}, state}
      end)
      {{parent, kind, meta, clauses}, state}
    end)
  end

  defp replay_origins(bytecode, {:elixir_v1, info, specs} = payload, definitions) do
    with {:ok, original} <- replay_core(info.module, payload),
         first_column = :cerl_trees.fold(&largest_core_column/2, 0, original) + 1,
         {definitions, locations} <- mark_origin_columns(definitions, first_column),
         {:ok, marked} <- replay_core(info.module, {:elixir_v1, %{info | definitions: definitions}, specs}),
         ^original <- restore_origin_columns(marked, locations),
         {:ok, _, replay, _warnings} <- :compile.noenv_forms(marked,
           [:no_spawn_compiler_process, :from_core, :no_core_prepare, :no_auto_import, :return,
            {:source, String.to_charlist(info.file)}]),
         true <- matching_executable_chunks?(bytecode, replay) do
      replayed_origins(marked, locations, final_fun_targets(bytecode))
    else
      _ -> %{}
    end
  rescue
    _ -> %{}
  end

  # Only replay the pinned default lowering. Emit warnings from the original
  # compilation and keep user-supplied compiler directives out of this pass.
  defp replay_core(module, payload) do
    with {:ok, forms} <- :elixir_erl.debug_info(:erlang_v1, module, payload, []),
         [[:no_auto_import]] <- for({:attribute, _, :compile, options} <- forms, do: options),
         {:ok, core, _warnings} <- :elixir_erl_compiler.erl_to_core(forms, []) do
      {:ok, core}
    end
  end

  defp largest_core_column(node, largest) do
    Enum.reduce(:cerl.get_ann(node), largest, fn
      {line, column}, largest when is_integer(line) and is_integer(column) -> max(column, largest)
      _, largest -> largest
    end)
  end

  defp mark_origin_columns(definitions, first_column) do
    map_origin_sites(definitions, %{}, fn
      {:fn, meta, clauses} = node, _parent, locations ->
        case Keyword.fetch(meta, :exnative_origin_site) do
          {:ok, site} ->
            column = first_column + site
            location = :erl_anno.location(:elixir_erl.get_ann(meta))
            {{:fn, Keyword.put(meta, :column, column), clauses}, Map.put(locations, column, {site, location})}
          :error -> {node, locations}
        end
      node, _, locations -> {node, locations}
    end)
  end

  defp restore_origin_columns(core, locations) do
    :cerl_trees.map(fn node ->
      annotations = Enum.map(:cerl.get_ann(node), fn
        {line, column} when is_integer(line) and is_map_key(locations, column) ->
          elem(Map.fetch!(locations, column), 1)
        annotation -> annotation
      end)
      :cerl.set_ann(node, annotations)
    end, core)
  end

  defp matching_executable_chunks?(bytecode, replay) do
    # An identity is accepted only when every original executable chunk,
    # including code, lines, and the function table, is byte-for-byte identical.
    ignored = [~c"Dbgi", ~c"Docs", ~c"ExCk"]
    with {:ok, module, original} <- :beam_lib.all_chunks(bytecode),
         {:ok, ^module, marked} <- :beam_lib.all_chunks(replay) do
      Map.drop(Map.new(original), ignored) == Map.drop(Map.new(marked), ignored)
    else
      _ -> false
    end
  end

  defp final_fun_targets(bytecode) do
    with {:ok, {_, [{:atoms, atoms}, {~c"FunT", <<count::32, entries::binary>>}]}} <-
           :beam_lib.chunks(bytecode, [:atoms, ~c"FunT"]),
         true <- byte_size(entries) == count * 24 do
      atoms = Map.new(atoms)
      for <<index::32, arity::32, _label::32, _number::32, _captured::32, _uniq::32 <- entries>>,
          {:ok, name} <- [Map.fetch(atoms, index)],
          reduce: %{} do
        targets -> Map.update(targets, name, [arity], &[arity | &1])
      end
    else
      _ -> %{}
    end
  end

  defp replayed_origins(core, locations, final_targets) do
    :cerl_trees.fold(fn node, origins ->
      annotations = :cerl.get_ann(node)
      with :fun <- :cerl.type(node),
           {:id, {0, 0, name}} <- List.keyfind(annotations, :id, 0),
           [{line, column}] when is_integer(line) <- Enum.filter(annotations, &match?({line, _} when is_integer(line), &1)),
           {:ok, {site, _}} <- Map.fetch(locations, column) do
        origin =
          case Map.get(final_targets, name, []) do
            [arity] -> %{name: Atom.to_string(name), arity: arity}
            _ -> nil
          end
        Map.update(origins, site, origin, fn _ -> nil end)
      else
        _ -> origins
      end
    end, %{}, core)
  end

  defp anonymous_origins(bytecode, definitions) do
    locals =
      case :beam_lib.chunks(bytecode, [:locals]) do
        {:ok, {_, [locals: locals]}} -> locals
        _ -> []
      end

    declared = MapSet.new(definitions, fn {identity, _, _, _} -> identity end)

    origins =
      Enum.reduce(locals, %{}, fn {name, arity}, acc ->
        with false <- MapSet.member?(declared, {name, arity}),
             {parent, source_arity} <- Code.Identifier.extract_anonymous_fun_parent(name),
             {width, ""} <- Integer.parse(source_arity) do
          origin = %{name: Atom.to_string(name), arity: arity}
          Map.update(acc, {parent, width}, [origin], &[origin | &1])
        else
          _ -> acc
        end
      end)

    if Enum.any?(origins, fn {_parent, frames} ->
         length(frames) > length(Enum.uniq_by(frames, & &1.arity))
       end) do
      facts = function_facts(bytecode, origins |> Map.keys() |> MapSet.new())

      Map.new(origins, fn {parent, frames} ->
        {parent, Enum.map(frames, fn frame ->
          Map.merge(frame, Map.get(facts, {frame.name, frame.arity}, %{}))
        end)}
      end)
    else
      origins
    end
  end

  defp function_facts(bytecode, parents) do
    with {:ok, module, code, lines} <- beam_locations(bytecode) do
      captures =
        for {:function, name, arity, _, instructions} <- code,
            MapSet.member?(parents, {name, arity}),
            entry <- parameter_captures(instructions, arity),
            reduce: %{} do
          facts ->
            {target, signature} = entry
            Map.update(facts, target, [signature], &[signature | &1])
        end

      returned_slots =
        for {:function, name, arity, _, instructions} <- code,
            MapSet.member?(parents, {name, arity}),
            {target, slot} <- returned_tuple_slots(instructions, module),
            reduce: %{} do
          facts -> Map.update(facts, target, [slot], &[slot | &1])
        end

      returned_tags =
        for {:function, name, arity, _, instructions} <- code,
            MapSet.member?(parents, {name, arity}),
            {target, tag} <- returned_case_tags(instructions, module),
            reduce: %{} do
          facts -> Map.update(facts, target, [tag], &[tag | &1])
        end

      for {:function, name, arity, _, [{:line, index} | _] = instructions} <- code,
          {:ok, location} <- [Map.fetch(lines, index)],
          into: %{},
          do: {{Atom.to_string(name), arity},
            %{location: location, literal_raise: literal_raise(instructions),
              nested_local_calls: nested_local_calls(instructions, module),
              captured_parameters: unique_capture(captures[{name, arity}]),
              returned_slot: unique_capture(returned_slots[{name, arity}]),
              returned_tag: unique_capture(returned_tags[{name, arity}])}}
    else
      _ -> %{}
    end
  end

  defp nested_local_calls([
    {:line, _}, {:label, _}, {:func_info, {:atom, owner}, _, 0}, {:label, _},
    {:allocate, 0, 0}, {:call, 0, {inner_owner, inner, 0}},
    {:call_last, 1, {outer_owner, outer, 1}, 0}
  ], owner) when inner_owner == owner and outer_owner == owner do
    {Atom.to_string(inner), Atom.to_string(outer)}
  end

  defp nested_local_calls(_instructions, _owner), do: nil

  # Prove the returned tuple's slots from its input registers. The creation
  # order alone cannot establish which function the caller receives in a slot.
  defp returned_tuple_slots([
    {:line, _}, {:label, _}, {:func_info, {:atom, owner}, _, arity}, {:label, _},
    {:test_heap, _, arity} | instructions
  ], owner) do
    {creations, tail} = Enum.split_while(instructions, &match?({:make_fun3, {^owner, _, _}, _, _, _, _}, &1))

    with [{:put_tuple2, {:x, 0}, {:list, registers}}, :return] <- tail,
         width when width > 1 <- length(registers),
         ^width <- length(creations),
         ^width <- length(Enum.uniq(registers)) do
      targets = Map.new(creations, fn {:make_fun3, {_, name, arity}, _, _, register, _} ->
        {register, {name, arity}}
      end)

      if map_size(targets) == width and Enum.all?(registers, &Map.has_key?(targets, &1)) do
        Enum.with_index(registers, fn register, index -> {Map.fetch!(targets, register), {width, index}} end)
      else
        []
      end
    else
      _ -> []
    end
  end

  defp returned_tuple_slots(_instructions, _owner), do: []

  # A one-argument literal switch can return otherwise indistinguishable closures.
  # The selection table and each label's return register prove the mapping.
  defp returned_case_tags([
    {:line, _}, {:label, _}, {:func_info, {:atom, owner}, _, 1}, {:label, _},
    {:select_val, {:x, 0}, {:f, failure}, {:list, selections}} | instructions
  ], owner) do
    {arms, last} = Enum.split(instructions, -2)
    selections = Enum.chunk_every(selections, 2)
    tags =
      for [selection, {:f, label}] <- selections,
          tag = returned_case_tag(selection),
          into: %{},
          do: {label, tag}
    arms = Enum.chunk_every(arms, 4)

    targets =
      for [{:label, label}, {:test_heap, _, 0},
           {:make_fun3, {^owner, name, arity}, _, _, {:x, 0}, {:list, []}},
           :return] <- arms, into: %{}, do: {label, {name, arity}}

    with [{:label, ^failure}, {:case_end, {:x, 0}}] <- last,
         size when size > 1 <- map_size(tags),
         ^size <- length(selections),
         ^size <- length(arms),
         ^size <- map_size(targets),
         true <- Enum.all?(Map.keys(tags), &Map.has_key?(targets, &1)),
         ^size <- targets |> Map.values() |> Enum.uniq() |> length() do
      Enum.map(tags, fn {label, tag} -> {Map.fetch!(targets, label), tag} end)
    else
      _ -> []
    end
  end

  # The atom test sends non-atoms to the integer arm. Both exact comparisons
  # fail to the same case_end and each success returns its own closure.
  defp returned_case_tags([
    {:line, _}, {:label, _}, {:func_info, {:atom, owner}, _, 1}, {:label, _},
    {:test, :is_atom, {:f, integer_arm}, [x: 0]},
    {:test, :is_eq_exact, {:f, failure}, [{:tr, {:x, 0}, {:t_atom, :any}}, {:atom, atom}]},
    {:test_heap, {:alloc, [words: 0, floats: 0, funs: 1]}, 0},
    {:make_fun3, {owner, atom_name, atom_arity}, _, _, {:x, 0}, {:list, []}},
    :return,
    {:label, integer_arm},
    {:test, :is_eq_exact, {:f, failure}, [x: 0, integer: integer]},
    {:test_heap, {:alloc, [words: 0, floats: 0, funs: 1]}, 0},
    {:make_fun3, {owner, integer_name, integer_arity}, _, _, {:x, 0}, {:list, []}},
    :return,
    {:label, failure}, {:case_end, {:x, 0}}
  ], owner)
  when integer_arm != failure and {atom_name, atom_arity} != {integer_name, integer_arity} do
    [
      {{atom_name, atom_arity}, returned_case_tag({:atom, atom})},
      {{integer_name, integer_arity}, returned_case_tag({:integer, integer})}
    ]
  end

  # Prove each complete binary from the 16-bit prefix selection and the arm's
  # exact-length suffix comparison. OTP sorts the selection independently of source order.
  defp returned_case_tags([
    {:line, _}, {:label, _}, {:func_info, {:atom, owner}, _, 1}, {:label, _},
    {:test, :bs_start_match3, {:f, not_bits}, 1, [x: 0], {:x, 1}},
    {:bs_get_position, {:x, 1}, {:x, 0}, 2},
    {:bs_match, {:f, failure}, {:x, 1},
      {:commands, [{:ensure_at_least, 16, 1}, {:integer, 2, {:literal, []}, 16, 1, {:x, 2}}]}},
    {:select_val, {:tr, {:x, 2}, {:t_integer, {0, 65535}}}, {:f, failure},
      {:list, [{:integer, first}, {:f, first_label}, {:integer, second}, {:f, second_label}]}}
    | instructions
  ], owner) when first in 0..65535 and second in 0..65535 and first != second and
      first_label != second_label and failure not in [first_label, second_label] and
      not_bits not in [first_label, second_label, failure] do
    {arms, tail} = Enum.split(instructions, -6)
    prefixes = %{first_label => first, second_label => second}

    with [{:label, ^failure}, {:bs_set_position, {:x, 1}, {:x, 0}},
          {:bs_get_tail, {:x, 1}, {:x, 0}, 2}, {:case_end, {:x, 0}},
          {:label, ^not_bits}, {:case_end, {:x, 0}}] <- tail,
         [left, right] <- Enum.chunk_every(arms, 5),
         {left_label, left_target, left_tag} <- binary_case_arm(left, owner, failure, prefixes),
         {right_label, right_target, right_tag} <- binary_case_arm(right, owner, failure, prefixes),
         true <- left_label != right_label and left_target != right_target do
      [{left_target, left_tag}, {right_target, right_tag}]
    else
      _ -> []
    end
  end

  defp returned_case_tags(_instructions, _owner), do: []

  defp binary_case_arm([
    {:label, label},
    {:bs_match, {:f, failure}, {:x, 1}, {:commands, [{:ensure_exactly, width}, {:"=:=", nil, width, suffix}]}},
    {:test_heap, {:alloc, [words: 0, floats: 0, funs: 1]}, 0},
    {:make_fun3, {owner, name, 0}, _, _, {:x, 0}, {:list, []}}, :return
  ], owner, failure, prefixes) when width in [8, 16, 24] and is_integer(suffix) and suffix >= 0 do
    with {:ok, prefix} <- Map.fetch(prefixes, label),
         true <- suffix < Integer.pow(2, width) do
      value = <<prefix::16, suffix::size(width)>>
      {label, {name, 0}, {:binary, Base.encode16(value, case: :lower)}}
    else
      _ -> nil
    end
  end

  defp binary_case_arm(_instructions, _owner, _failure, _prefixes), do: nil

  defp returned_case_tag({:atom, value}), do: {:atom, Atom.to_string(value)}
  defp returned_case_tag({:integer, value}), do: {:integer, Integer.to_string(value)}
  defp returned_case_tag(_selection), do: nil

  # Follow parameters through the pinned BEAM's straight-line closure creation.
  # Reject the whole proof on unknown instructions or control-flow edges.
  defp parameter_captures([{:line, _}, {:label, _}, {:func_info, _, _, arity}, {:label, _} | instructions], arity) do
    arguments = Map.new(0..(arity - 1)//1, &{{:x, &1}, &1})

    case Enum.reduce_while(instructions, {arguments, []}, fn instruction, state ->
           case capture_step(instruction, state) do
             :unknown -> {:halt, :unknown}
             proven -> {:cont, proven}
           end
         end) do
      :unknown -> []
      {_registers, captures} -> captures
    end
  end

  defp parameter_captures(_instructions, _arity), do: []

  defp unique_capture(captures) do
    case Enum.uniq(captures || []) do
      [signature] -> signature
      _ -> nil
    end
  end

  defp capture_step({:make_fun3, {_, name, arity}, _, _, destination, {:list, inputs}}, {registers, captures}) do
    signature = Enum.map(inputs, &Map.get(registers, &1))
    captures =
      if signature != [] and Enum.all?(signature, &is_integer/1),
        do: [{{name, arity}, Enum.sort(signature)} | captures],
        else: [{{name, arity}, nil} | captures]
    {Map.delete(registers, destination), captures}
  end

  defp capture_step({:move, source, destination}, {registers, captures}) do
    registers =
      case Map.fetch(registers, source) do
        {:ok, parameter} -> Map.put(registers, destination, parameter)
        :error -> Map.delete(registers, destination)
      end
    {registers, captures}
  end

  defp capture_step({:put_tuple2, destination, {:list, _}}, {registers, captures}),
    do: {Map.delete(registers, destination), captures}

  defp capture_step({:init_yregs, {:list, initialized}}, {registers, captures}),
    do: {Map.drop(registers, initialized), captures}

  defp capture_step({operation, _, _}, {registers, captures}) when operation in [:call_ext, :call],
    do: {Map.reject(registers, fn {{bank, _}, _} -> bank == :x end), captures}

  defp capture_step({:test_heap, _, live}, {registers, captures}),
    do: {Map.reject(registers, fn {{bank, index}, _} -> bank == :x and index >= live end), captures}

  defp capture_step({operation, _, live}, {registers, captures}) when operation == :allocate,
    do: reset_frame(registers, captures, live)

  defp capture_step({:allocate_heap, _, _, live}, {registers, captures}),
    do: reset_frame(registers, captures, live)

  defp capture_step({:deallocate, _}, {registers, captures}),
    do: {Map.reject(registers, fn {{bank, _}, _} -> bank == :y end), captures}

  defp capture_step({:line, _}, state), do: state
  defp capture_step(:return, state), do: state
  defp capture_step(_instruction, _state), do: :unknown

  defp reset_frame(registers, captures, live),
    do: {Map.reject(registers, fn {{bank, index}, _} -> bank != :x or index >= live end), captures}

  # Match the full terminal instruction sequence of a literal RuntimeError in
  # the pinned compiler. A string appearing elsewhere is insufficient.
  defp literal_raise([
    {:line, _}, {:label, _}, {:func_info, _, _, _}, {:label, _},
    {:allocate, 0, 0},
    {:move, {:literal, message}, {:x, 0}},
    {:call_ext, 1, {:extfunc, RuntimeError, :exception, 1}},
    {:move, {:literal, [error_info: %{module: Exception}]}, {:x, 2}},
    {:move, {:atom, :none}, {:x, 1}},
    {:call_ext_last, 3, {:extfunc, :erlang, :error, 3}, 0}
  ]) when is_binary(message), do: Base.encode16(message, case: :lower)

  defp literal_raise(_instructions), do: nil

  defp beam_locations(bytecode) do
    with {:ok, {module, [{~c"Line", chunk}]}} <- :beam_lib.chunks(bytecode, [~c"Line"]),
         {:ok, lines} <- line_locations(chunk),
         {:beam_file, ^module, _, _, _, code} <- :beam_disasm.file(bytecode) do
      {:ok, module, code, lines}
    else
      _ -> :error
    end
  end

  defp direct_float_frames(bytecode, definitions) do
    operations = %{:+ => :fadd, :- => :fsub, :* => :fmul, :/ => :fdiv}
    candidates =
      for {key, visibility, _, [{_, _, [], {{:., _, [:erlang, operation]}, _, [left, right]}}]} <- definitions,
          visibility in [:def, :defp],
          float_operand?(left) and float_operand?(right),
          {:ok, opcode} <- [Map.fetch(operations, operation)],
          into: %{},
          do: {key, {operation, opcode}}

    with false <- map_size(candidates) == 0,
         {:ok, _, code, lines} <- beam_locations(bytecode) do
      for {:function, name, arity, _, instructions} <- code,
          key = {name, arity},
          {:ok, {operation, opcode}} <- [Map.fetch(candidates, key)],
          {_, {_, _}} = frame <- [direct_float_frame(instructions, lines, operation, opcode)],
          into: %{},
          do: {key, frame}
    else
      _ -> %{}
    end
  end

  defp float_operand?(value) when is_number(value), do: true
  defp float_operand?({name, _, context}) when is_atom(name) and is_atom(context), do: true
  defp float_operand?(_value), do: false

  # A source body with one arithmetic expression must have one relevant BEAM
  # instruction. The bare float opcode and generic multiplication have different blame.
  defp direct_float_frame(instructions, lines, operation, opcode) do
    {_, sites} =
      Enum.reduce(instructions, {nil, []}, fn
        {:line, index}, {_, sites} -> {Map.get(lines, index), sites}
        {:bif, ^opcode, {:f, 0}, _, _}, {location, sites} ->
          {location, [{:bare, location} | sites]}
        {:gc_bif, :*, {:f, 0}, _, [_, _], _}, {location, sites} when operation == :* ->
          {location, [{:multiply, location} | sites]}
        {:bif, ^operation, _, _, _}, {location, sites} -> {location, [nil | sites]}
        {:gc_bif, ^operation, _, _, _, _}, {location, sites} -> {location, [nil | sites]}
        _, state -> state
      end)

    case sites do
      [location] -> location
      _ -> nil
    end
  end

  defp receive_timeout_frames(bytecode, definitions) do
    parents =
      for {key, _, _, clauses} <- definitions,
          receive_timeout_candidate?(clauses),
          into: MapSet.new(),
          do: key

    with false <- MapSet.size(parents) == 0,
         {:ok, module, code, lines} <- beam_locations(bytecode) do
      for {:function, name, 1, entry, instructions} <- code,
          MapSet.member?(parents, {name, 1}),
          {:ok, index} <- [receive_timeout_line(instructions, module, name, entry)],
          {:ok, {_, line} = location} <- [Map.fetch(lines, index)],
          line > 0,
          into: %{},
          do: {{name, 1}, location}
    else
      _ -> %{}
    end
  end

  defp receive_timeout_candidate?([{_, [_], [], {:receive, _, [[do: arms, after: _]]}}]) do
    match?([{:->, _, [[tag], _]}] when is_atom(tag), arms)
  end

  defp receive_timeout_candidate?(_clauses), do: false

  # OTP reports the loaded wait instruction's line. In this single arm the
  # non-tail call retains its line marker, with no later marker before the wait.
  defp receive_timeout_line([
         {:line, _}, {:label, _}, {:func_info, {:atom, module}, {:atom, name}, 1},
         {:label, entry}, {:allocate, 1, 1}, {:move, {:x, 0}, {:y, 0}},
         {:label, loop}, {:loop_rec, {:f, wait}, {:x, 0}},
         {:test, :is_eq_exact, {:f, skip}, [{:x, 0}, {:atom, _tag}]},
         :remove_message, {:trim, 1, 0}, {:move, {:literal, message}, {:x, 0}},
         {:line, index}, {:call_ext, 1, {:extfunc, IO, :puts, 1}},
         {:move, {:atom, _received}, {:x, 0}}, {:deallocate, 0}, :return,
         {:label, skip}, {:loop_rec_end, {:f, loop}},
         {:label, wait}, {:wait_timeout, {:f, loop}, {:y, 0}}, :timeout,
         {:move, {:atom, _timed_out}, {:x, 0}}, {:deallocate, 1}, :return
       ], module, name, entry) when is_binary(message), do: {:ok, index}

  defp receive_timeout_line(_instructions, _module, _name, _entry), do: :error

  defp with_frames(bytecode, definitions) do
    parents =
      for {key, _, _, clauses} <- definitions,
          Enum.any?(clauses, fn {_, _, _, body} -> has_with_else?(body) end),
          into: MapSet.new(),
          do: key

    if MapSet.size(parents) == 0 do
      %{}
    else
      with_frames_from_beam(bytecode, parents)
    end
  end

  defp has_with_else?(body) do
    {_, found} = Macro.prewalk(body, false, fn
      {:with, _, args} = node, found when is_list(args) ->
        options = List.last(args)
        {node, found or (is_list(options) and Keyword.has_key?(options, :else))}

      node, found -> {node, found}
    end)
    found
  end

  defp with_frames_from_beam(bytecode, parents) do
    with {:ok, module, code, lines} <- beam_locations(bytecode) do
      helpers =
        for {:function, name, arity, _, [{:line, line} | _] = instructions} <- code,
            {:ok, location} <- [Map.fetch(lines, line)],
            {_, _} <- [Code.Identifier.extract_anonymous_fun_parent(name)],
            with_failure_helper?(instructions),
            into: %{},
            do: {{module, name, arity}, {name, arity, location, with_clause_signature(instructions, arity)}}

      for {:function, name, arity, _, instructions} <- code,
          MapSet.member?(parents, {name, arity}),
          {location, helper, helper_arity, caller} <- with_calls(instructions, helpers, lines, {name, arity}),
          reduce: %{} do
        frames ->
          {_, _, _, signature} = Map.fetch!(helpers, {module, helper, helper_arity})
          frame = %{
            location: location,
            name: Atom.to_string(helper),
            arity: helper_arity,
            caller: caller,
            signature: signature
          }
          Map.update(frames, {name, arity}, [frame], &[frame | &1])
      end
    else
      _ -> %{}
    end
  end

  # Recognize the failure branch emitted by the pinned Elixir compiler.
  defp with_failure_helper?([
         {:put_tuple2, {:x, 0}, {:list, [{:atom, :else_clause}, _]}},
         {:call_ext_only, 1, {:extfunc, :erlang, :error, 1}} | _
       ]), do: true
  defp with_failure_helper?([_ | rest]), do: with_failure_helper?(rest)
  defp with_failure_helper?([]), do: false

  # A single atom-returning else clause tests the failed value in x0, and
  # either returns that atom or raises with the original value still in x0.
  defp with_clause_signature([
         {:line, _}, {:label, _}, {:func_info, _, _, _}, {:label, _},
         {:test, :is_eq_exact, {:f, failure}, operands},
         {:move, {:atom, result}, {:x, 0}}, :return,
         {:label, failure}, {:test_heap, 3, 1},
         {:put_tuple2, {:x, 0}, {:list, [{:atom, :else_clause}, {:x, 0}]}},
         {:call_ext_only, 1, {:extfunc, :erlang, :error, 1}}
       ], arity) do
    case {arity, operands} do
      {1, [{:x, 0}, {:atom, atom}]} -> {{:literal, Atom.to_string(atom)}, Atom.to_string(result)}
      {2, [{:x, 1}, {:x, 0}]} -> {:pin, Atom.to_string(result)}
      _ -> nil
    end
  end

  defp with_clause_signature(_instructions, _arity), do: nil

  defp with_calls(instructions, helpers, lines, {name, arity}) do
    {_, calls} =
      Enum.reduce(instructions, {nil, []}, fn instruction, {location, calls} ->
        case instruction do
          {:line, line} -> {Map.get(lines, line), calls}
          {:call, _, target} ->
            caller = %{name: Atom.to_string(name), arity: arity}
            {location, with_call(helpers, target, location, caller, calls)}
          {:call_only, _, target} -> {location, with_call(helpers, target, :tail, nil, calls)}
          {:call_last, _, target, _} -> {location, with_call(helpers, target, :tail, nil, calls)}
          _ -> {location, calls}
        end
      end)

    calls
    |> Enum.uniq()
    |> Enum.group_by(fn {_, helper, arity, _} -> {helper, arity} end)
    |> Map.values()
    |> Enum.flat_map(fn
      [{location, _, _, _} = call] when is_tuple(location) -> [call]
      _ -> []
    end)
  end

  defp with_call(helpers, target, site, caller, calls) do
    case Map.get(helpers, target) do
      {name, arity, location, _signature} when location == site or site == :tail ->
        [{location, name, arity, caller} | calls]

      {name, arity, _location, _signature} -> [{:unknown, name, arity, nil} | calls]
      _ -> calls
    end
  end

  # OTP emits the version-zero Line header followed by compactly tagged file
  # switches and line numbers. File index zero has no serialized path.
  defp line_locations(<<0::32, _flags::32, _instructions::32, count::32, files::32, rest::binary>>) do
    with {:ok, lines, rest} <- read_lines(count, rest, 0, []),
         {:ok, files} <- read_line_files(files, rest, []) do
      paths = files |> Enum.with_index(1) |> Map.new(fn {file, index} -> {index, file} end)

      locations =
        for {{file, line}, index} <- Enum.with_index(lines, 1),
            {:ok, path} <- [Map.fetch(paths, file)],
            into: %{},
            do: {index, {path, line}}

      {:ok, locations}
    end
  end

  defp line_locations(_data), do: :error

  defp read_lines(0, rest, _file, lines), do: {:ok, Enum.reverse(lines), rest}

  defp read_lines(count, rest, file, lines) do
    case compact_line_item(rest) do
      {1, line, rest} -> read_lines(count - 1, rest, file, [{file, line} | lines])
      {2, index, rest} -> read_lines(count, rest, index, lines)
      _ -> :error
    end
  end

  defp compact_line_item(<<value::4, 0::1, tag::3, rest::binary>>), do: {tag, value, rest}
  defp compact_line_item(<<value::3, 1::2, tag::3, low, rest::binary>>), do: {tag, value * 256 + low, rest}

  defp compact_line_item(<<size::3, 3::2, tag::3, rest::binary>>) when size < 7 do
    length = size + 2

    case rest do
      <<value::binary-size(^length), rest::binary>> -> {tag, :binary.decode_unsigned(value), rest}
      _ -> :error
    end
  end

  defp compact_line_item(_data), do: :error

  defp read_line_files(0, <<>>, files), do: {:ok, Enum.reverse(files)}

  defp read_line_files(count, <<size::16, name::binary-size(size), rest::binary>>, files) when count > 0 do
    if String.valid?(name), do: read_line_files(count - 1, rest, [Path.expand(name) | files]), else: :error
  end

  defp read_line_files(_count, _data, _files), do: :error
end
