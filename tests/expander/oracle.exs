# Records the expander's oracle (docs/plan_context/native-expander.md,
# stage 1): for every module a compilation defines, the debug info Elixir
# writes for it, the `{:elixir_v1, info, typespecs}` payload of its
# `:debug_info_v1` chunk, which holds the module's definitions as Elixir
# expanded them. A compilation tracer takes each module's bytecode as
# Elixir defines it (`{:on_module, bytecode, _}`). Each recording is a
# sorted list of `{module, payload}` in deterministic external term
# format. It runs only in tests; nothing it produces ships.
#
#   elixir oracle.exs program FRONTEND ROOT PROGRAM OUT
#   elixir oracle.exs reject FRONTEND ROOT PROGRAM OUT
#   elixir oracle.exs stdlib FRONTEND OUT
#   elixir oracle.exs project FRONTEND PROJECT OUT ATOMS
#   elixir oracle.exs atoms BUILD OUT
#   elixir oracle.exs summary DIR
#
# FRONTEND is the packaged frontend the compiler runs (the flake's
# compiledFrontend), whose capture.exs and project.exs load every module
# of their layer. With program, the frontend compiles PROGRAM, a path
# relative to ROOT, as it compiles a single file
# (`ExNative.Frontend.Capture.compile/2`), under its relative path, so
# that the recording names no directory, and records the warnings
# Elixir's expansion emits as it compiles PROGRAM into OUT.warnings
# (ExpansionOracle.warnings says which and how). With reject, it compiles a
# program Elixir must reject the same way, and records the errors Elixir
# reports for it and the exception it stops with (ExpansionOracle.rejection
# says how), with the warnings it emits before it stops in OUT.warnings,
# failing when Elixir compiles it. With stdlib, it compiles every
# module of ExNative's own standard library from its source
# (`ExNative.Frontend.Stdlib.compile/1`, as a program that reaches it would
# compile it where the packaged frontend's store does not hold it) and
# records the modules under their public names, with the directory of the frontend in each
# recorded path made `frontend`, as native stack frames name those files.
# With project, the frontend's project scheduler builds the Mix project in
# PROJECT, a writable copy, into MIX_BUILD_PATH (its dependencies, then
# the project, as the scheduler oracle in tests/scheduler builds one), and
# it records every module the build writes whose debug info is Elixir's,
# the project's and its dependencies', with PROJECT's directory in each
# path made empty and the build path's `_build/`. A project that fails to
# compile records nothing, and OUT.status says `error`, or `ok` when it
# compiles. ATOMS is a file the atoms mode wrote from a first build of the
# same project, whose atoms the build creates first, in that order, or
# `-`: a map orders its atom keys by when each atom was created, and a
# parallel build creates them in whatever order its workers reach them, so
# a macro that defines clauses by iterating such a map (Postgrex's
# `ErrorCode.name_to_code/1` iterates `Enum.group_by/2`'s result) defines
# them in another order from one build to the next unless the atoms exist
# first (tests/scheduler/atoms.exs, whose collection the atoms mode
# repeats, says the same for the scheduler's oracle). With atoms, it writes
# to OUT every atom the beams under BUILD hold, sorted, or none when BUILD
# holds no beam. Every recording puts the clauses of a definition that
# runs the same in any clause order in one order (ExpansionOracle.canonical
# says which and why). Each fails when a recording still holds the path of
# the frontend, of what it compiles or of its working directory. Run without
# the compiler, the frontend parses with Elixir's parser, so the
# recordings depend on the frontend and the sources, not on ExNative's
# parser. With summary, it prints how many modules and definitions the
# recordings under DIR hold.
defmodule ExpansionOracle do
  def trace({:on_module, bytecode, _}, _env) do
    {:ok, {module, [debug_info: {:debug_info_v1, :elixir_erl, payload}]}} =
      :beam_lib.chunks(bytecode, [:debug_info])

    :ets.insert(__MODULE__, {module, payload})
    :ok
  end

  def trace(_event, _env), do: :ok

  def start(frontend) do
    Code.require_file("capture.exs", frontend)
    :ets.new(__MODULE__, [:public, :named_table, :bag])
    Code.put_compiler_option(:tracers, [__MODULE__ | Code.get_compiler_option(:tracers)])
  end

  # A program Elixir rejects: `{:rejected, errors, raised}`, each error the
  # line, column (or nil) and message of a diagnostic Elixir reported as an
  # error, in order, and raised the exception's module when compilation
  # ended with one other than CompileError, which ends every error Elixir
  # reports, or nil. A program Elixir compiles fails the recording.
  def rejection({{:ok, _}, _diagnostics}, program) do
    raise "Elixir compiles #{program}, which tests/expander/rejects holds as rejected"
  end

  def rejection({{:error, error}, diagnostics}, _program) do
    errors =
      for %{severity: :error, position: position, message: message} <- diagnostics do
        case position do
          {line, column} -> {line, column, message}
          line -> {line, nil, message}
        end
      end

    raised =
      case error do
        %CompileError{} -> nil
        %module{} -> module
      end

    :erlang.term_to_binary({:rejected, errors, raised}, [:deterministic])
  end

  def absent!(binary, absent) do
    for path <- absent, :binary.match(binary, path) != :nomatch do
      raise "the recording holds the path #{path}"
    end
  end

  # The warnings Elixir's expansion emits, each from
  # `elixir_errors:file_warn/4`, which names the Erlang module whose
  # `format_error/1` words it and the warning's reason, then emits the
  # diagnostic with `emit_diagnostic/6`. A trace of both calls, in every
  # process the compilation spawns, pairs each diagnostic with the module
  # and reason its `file_warn/4` call gave, and leaves out the diagnostics
  # that other code emits, such as the Erlang compiler's. The trace's
  # strictly monotonic timestamps put the warnings in the order Elixir
  # emitted them.
  def trace_warnings do
    tracer = spawn(fn -> collect([]) end)
    {:module, _} = Code.ensure_loaded(:elixir_errors)
    1 = :erlang.trace_pattern({:elixir_errors, :file_warn, 4}, true, [:global])
    1 = :erlang.trace_pattern({:elixir_errors, :emit_diagnostic, 6}, true, [:local])
    flags = [:call, :set_on_spawn, :strict_monotonic_timestamp, {:tracer, tracer}]
    1 = :erlang.trace(self(), true, flags)
    tracer
  end

  defp collect(events) do
    receive do
      {:events, from} -> send(from, {:events, Enum.reverse(events)})
      event -> collect([event | events])
    end
  end

  # Each warning `{emitter, reason, file, position, span, message, site}`:
  # the module that worded it, the reason's name (its tuple's first
  # element), the diagnostic's file, position and span, the message, and
  # the module, function and arity of its stack trace's entry, or nil.
  def warnings(tracer) do
    :erlang.trace(self(), false, [:call])
    ref = :erlang.trace_delivered(:all)

    receive do
      {:trace_delivered, :all, ^ref} -> :ok
    end

    send(tracer, {:events, self()})

    events =
      receive do
        {:events, events} -> events
      end

    {warnings, pending} =
      events
      |> Enum.sort_by(&elem(&1, tuple_size(&1) - 1))
      |> Enum.reduce({[], %{}}, fn
        {:trace_ts, pid, :call, {:elixir_errors, :file_warn, [_, _, emitter, reason]}, _}, {acc, pending} ->
          name = if is_tuple(reason), do: elem(reason, 0), else: reason
          {acc, Map.put(pending, pid, {emitter, name})}

        {:trace_ts, pid, :call, {:elixir_errors, :emit_diagnostic, args}, _}, {acc, pending}
        when is_map_key(pending, pid) ->
          [:warning, position, file, message, stacktrace, options] = args
          {{emitter, name}, pending} = Map.pop!(pending, pid)

          span =
            case List.keyfind(options, :span, 0) do
              {:span, {line, column}} -> {line, column}
              _ -> nil
            end

          site =
            case stacktrace do
              [{module, function, arity, _} | _] -> {module, function, arity}
              [] -> nil
            end

          message = :unicode.characters_to_binary(message)
          {[{emitter, name, file, position, span, message, site} | acc], pending}

        _, state ->
          state
      end)

    if pending != %{}, do: raise("a file_warn/4 call emitted no diagnostic: #{inspect(pending)}")
    Enum.reverse(warnings)
  end

  # Checker warnings arrive after expansion. Keep them
  # separate from the ordered file_warn trace. Parallel checkers can
  # deliver diagnostics in different orders, so compare by location.
  def checker_warnings(diagnostics) do
    for %{severity: :warning, message: message, position: at, span: span} <- diagnostics,
        String.starts_with?(message, "the following clause is redundant:") or
        String.contains?(message, "there is a macro with the same name and arity") or
          Regex.match?(~r"^this clause cannot match because a previous clause at line [0-9]+ matches the same pattern as this clause$", message) or
          Regex.match?(~r"^this clause cannot match because a previous clause at line [0-9]+ always matches$", message) or
          Regex.match?(~r"^this clause for .* cannot match because a previous clause at line [0-9]+ always matches$", message) do
      {line, column} = if is_tuple(at), do: at, else: {at, nil}
      {line, column, span, message}
    end
    |> Enum.sort()
  end

  def write_warnings(out, warnings, absent) do
    binary = :erlang.term_to_binary(warnings, [:deterministic])
    absent!(binary, absent)
    File.write!(out, binary)
  end

  def write(out, absent) do
    frames = for {module, payload} <- Enum.sort(:ets.tab2list(__MODULE__)), do: {module, canonical(payload)}
    binary = :erlang.term_to_binary(frames, [:deterministic])

    for path <- absent, :binary.match(binary, path) != :nomatch do
      raise "the recording holds the path #{path}"
    end

    File.write!(out, binary)
  end

  # The payload with the clauses of each definition that runs the same in
  # any clause order put in the order of their arguments: a definition
  # whose clauses all match literal arguments alone (atoms, numbers,
  # binaries), without guards, and never the same ones, so that any call
  # matches at most one clause. A macro may define such clauses by
  # iterating a map whose atom keys the VM created as it started, in an
  # order that differs from one start to the next and that no order of
  # creating atoms afterwards can fix (Postgrex.ErrorCode.name_to_code/1,
  # whose 257 names include eight the VM already holds, such as :warning
  # and :internal_error). Any other definition keeps its clauses in
  # Elixir's order, which may change what runs.
  def canonical({:elixir_v1, %{definitions: definitions} = info, specs}) do
    {:elixir_v1, %{info | definitions: Enum.map(definitions, &disjoint_order/1)}, specs}
  end

  def canonical(payload), do: payload

  defp disjoint_order({name, kind, meta, clauses} = definition) do
    patterns =
      for {_meta, args, [], _body} <- clauses, Enum.all?(args, &literal?/1), do: args

    if length(clauses) > 1 and length(patterns) == length(clauses) and
         length(Enum.uniq(patterns)) == length(patterns) do
      {name, kind, meta, Enum.sort_by(clauses, fn {_meta, args, _guards, _body} -> args end)}
    else
      definition
    end
  end

  defp literal?(term), do: is_atom(term) or is_number(term) or is_binary(term)

  # During a VM library comparison, restore just the recorded module
  # identity (including __MODULE__). Other atom data stays unchanged.
  def relative(module, module, replacement) when is_atom(module), do: replacement

  # Replaces the path prefix in every binary of term.
  def relative(term, prefix, replacement) when is_binary(term) and is_binary(prefix) do
    case :binary.match(term, prefix) do
      {0, length} -> replacement <> binary_part(term, length, byte_size(term) - length)
      _ -> term
    end
  end

  def relative([head | tail], prefix, replacement),
    do: [relative(head, prefix, replacement) | relative(tail, prefix, replacement)]

  def relative(term, prefix, replacement) when is_tuple(term),
    do: term |> Tuple.to_list() |> relative(prefix, replacement) |> List.to_tuple()

  # A struct too is walked as the map it is: Map.new/2 would ask for its
  # Enumerable implementation, which most structs lack.
  def relative(term, prefix, replacement) when is_map(term) do
    for {key, value} <- :maps.to_list(term),
        do: {relative(key, prefix, replacement), relative(value, prefix, replacement)},
        into: %{}
  end

  def relative(term, _prefix, _replacement), do: term
end

case System.argv() do
  ["program", frontend, root, program, out] ->
    ExpansionOracle.start(frontend)
    tracer = ExpansionOracle.trace_warnings()
    source = File.read!(Path.join(root, program))

    {status, diagnostics} = ExNative.Frontend.Capture.compile(source, program)
    case status do
      {:ok, _} -> :ok
      {:error, error} -> raise error
    end

    warnings = ExpansionOracle.warnings(tracer)
    absent = [Path.expand(frontend), Path.expand(root), File.cwd!()]
    ExpansionOracle.write(out, absent)
    ExpansionOracle.write_warnings(out <> ".warnings", warnings, absent)
    ExpansionOracle.write_warnings(out <> ".checker", ExpansionOracle.checker_warnings(diagnostics), absent)

  ["reject", frontend, root, program, out] ->
    ExpansionOracle.start(frontend)
    tracer = ExpansionOracle.trace_warnings()
    source = File.read!(Path.join(root, program))
    binary = ExpansionOracle.rejection(ExNative.Frontend.Capture.compile(source, program), program)
    warnings = ExpansionOracle.warnings(tracer)
    absent = [Path.expand(frontend), Path.expand(root), File.cwd!()]
    ExpansionOracle.absent!(binary, absent)
    File.write!(out, binary)
    ExpansionOracle.write_warnings(out <> ".warnings", warnings, absent)

  ["stdlib", frontend, out] ->
    ExpansionOracle.start(frontend)
    modules = Enum.sort(ExNative.Frontend.Stdlib.provided())
    # Compiled, never loaded from the packaged frontend's store, so that the
    # tracer sees each module defined.
    identities = for module <- modules do
      {own, _, _, _} = ExNative.Frontend.Stdlib.compile(module)
      {module, own}
    end
    directory = Path.expand(frontend)

    private = for {mod, _} <- :ets.tab2list(ExpansionOracle),
                  String.starts_with?(Atom.to_string(mod), "Elixir.ExNative.Std."), do: mod
    true = Enum.sort(private) == Enum.sort(Keyword.values(identities))

    # Helpers compiled by Code.require_file do not belong to the library.
    # Demand one fresh trace per declared module before replacing the table.
    entries =
      for {module, own} <- identities do
        [{^own, payload}] = :ets.lookup(ExpansionOracle, own)
        public =
          payload
          |> ExpansionOracle.relative(own, module)
          |> ExpansionOracle.relative(directory <> "/", "frontend/")
        {module, public}
      end

    :ets.delete_all_objects(ExpansionOracle)
    :ets.insert(ExpansionOracle, entries)
    ExpansionOracle.write(out, [directory, File.cwd!()])

  ["project", frontend, project, out, atoms] ->
    # First, before the frontend or Mix creates any.
    if atoms != "-" do
      atoms |> File.read!() |> :erlang.binary_to_term() |> Enum.each(&String.to_atom/1)
    end

    Code.require_file("project.exs", frontend)
    ExNative.Frontend.ParallelCompiler.install()
    project = Path.expand(project)
    build = System.fetch_env!("MIX_BUILD_PATH") |> Path.expand()
    Mix.start()
    # As the mix command does: archives such as Hex, whose SCM fetched
    # dependencies need, and MIX_PATH.
    Mix.Local.append_archives()
    Mix.Local.append_paths()

    {status, _diagnostics} =
      Mix.Project.in_project(:exnative_expander_oracle, project, fn _ ->
        # The project's configuration, which code may read as it compiles.
        Mix.Task.run("loadconfig")
        Mix.Task.run("deps.compile")
        Mix.Task.run("compile", ["--no-deps-check", "--return-errors", "--no-listeners"])
      end)

    :ets.new(ExpansionOracle, [:public, :named_table, :bag])

    if status in [:ok, :noop] do
      # Erlang dependencies carry Erlang's debug info, which is not the
      # expander's to reproduce.
      for path <- build |> Path.join("lib/*/ebin/*.beam") |> Path.wildcard(),
          {:ok, {module, [debug_info: {:debug_info_v1, :elixir_erl, payload}]}} <-
            [:beam_lib.chunks(String.to_charlist(path), [:debug_info])] do
        payload =
          payload
          |> ExpansionOracle.relative(project <> "/", "")
          |> ExpansionOracle.relative(build <> "/", "_build/")

        :ets.insert(ExpansionOracle, {module, payload})
      end

      if :ets.info(ExpansionOracle, :size) == 0, do: raise("#{project} compiled no Elixir module")
      absent = [project, build, Path.dirname(project), Path.expand(frontend), File.cwd!(), System.user_home!()]
      ExpansionOracle.write(out, absent)
      File.write!(out <> ".status", "ok\n")
    else
      File.write!(out <> ".status", "error\n")
    end

  ["atoms", build, out] ->
    atoms =
      for beam <- Path.wildcard(Path.join(build, "**/*.beam")),
          {:ok, {_, [atoms: atoms]}} = :beam_lib.chunks(String.to_charlist(beam), [:atoms]),
          {_, atom} <- atoms,
          uniq: true,
          do: Atom.to_string(atom)

    File.write!(out, :erlang.term_to_binary(Enum.sort(atoms)))

  ["summary", dir] ->
    recordings = dir |> Path.join("**/*.etf") |> Path.wildcard()

    # A program Elixir rejects is recorded as its errors, not as modules.
    {modules, definitions, rejected} =
      for path <- recordings, reduce: {0, 0, 0} do
        {modules, definitions, rejected} ->
          case path |> File.read!() |> :erlang.binary_to_term() do
            {:rejected, _errors, _raised} ->
              {modules, definitions, rejected + 1}

            recorded ->
              for {_module, {:elixir_v1, info, _typespecs}} <- recorded,
                  reduce: {modules, definitions, rejected} do
                {modules, definitions, rejected} ->
                  {modules + 1, definitions + length(info.definitions), rejected}
              end
          end
      end

    statuses = for path <- dir |> Path.join("**/*.etf.status") |> Path.wildcard(), do: File.read!(path)
    failed = Enum.count(statuses, &(&1 == "error\n"))

    IO.puts(
      "#{length(recordings)} recordings, #{modules} modules, #{definitions} definitions, " <>
        "#{rejected} rejected programs; " <>
        "#{length(statuses)} projects, #{failed} of them failing to compile"
    )

  _ ->
    IO.puts(:stderr, """
    usage: elixir oracle.exs program FRONTEND ROOT PROGRAM OUT
           elixir oracle.exs reject FRONTEND ROOT PROGRAM OUT
           elixir oracle.exs stdlib FRONTEND OUT
           elixir oracle.exs project FRONTEND PROJECT OUT
           elixir oracle.exs summary DIR\
    """)

    System.halt(2)
end
