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
#   elixir oracle.exs stdlib FRONTEND OUT
#   elixir oracle.exs summary DIR
#
# FRONTEND is the frontend the compiler runs, compiled or as source. With
# program, the frontend compiles PROGRAM, a path relative to ROOT, as it
# compiles a single file (`ExNative.Frontend.Capture.compile/2`), under its
# relative path, so that the recording names no directory. With stdlib, it
# compiles every module of ExNative's own standard library as a program
# that reaches it would (`ExNative.Frontend.Stdlib.binary/1`) and records
# the `ExNative.Std` modules, with the directory of the frontend in each
# recorded path made `frontend`, as native stack frames name those files. Either fails when a recording
# still holds the frontend's, ROOT's or the working directory's path. Run
# without the compiler, the frontend parses with Elixir's parser, so the
# recordings depend on the frontend and the programs, not on ExNative's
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

  def write(out, absent) do
    frames = Enum.sort(:ets.tab2list(__MODULE__))
    binary = :erlang.term_to_binary(frames, [:deterministic])

    for path <- absent, :binary.match(binary, path) != :nomatch do
      raise "the recording holds the path #{path}"
    end

    File.write!(out, binary)
  end

  # Replaces the prefix in every binary of term.
  def relative(term, prefix, replacement) when is_binary(term) do
    case :binary.match(term, prefix) do
      {0, length} -> replacement <> binary_part(term, length, byte_size(term) - length)
      _ -> term
    end
  end

  def relative([head | tail], prefix, replacement),
    do: [relative(head, prefix, replacement) | relative(tail, prefix, replacement)]

  def relative(term, prefix, replacement) when is_tuple(term),
    do: term |> Tuple.to_list() |> relative(prefix, replacement) |> List.to_tuple()

  def relative(term, prefix, replacement) when is_map(term),
    do: Map.new(term, fn {key, value} -> {relative(key, prefix, replacement), relative(value, prefix, replacement)} end)

  def relative(term, _prefix, _replacement), do: term
end

case System.argv() do
  ["program", frontend, root, program, out] ->
    ExpansionOracle.start(frontend)
    source = File.read!(Path.join(root, program))

    case ExNative.Frontend.Capture.compile(source, program) do
      {{:ok, _}, _diagnostics} -> :ok
      {{:error, error}, _diagnostics} -> raise error
    end

    ExpansionOracle.write(out, [Path.expand(frontend), Path.expand(root), File.cwd!()])

  ["stdlib", frontend, out] ->
    ExpansionOracle.start(frontend)
    modules = Enum.sort(ExNative.Frontend.Stdlib.provided())
    for module <- modules, do: true = is_binary(ExNative.Frontend.Stdlib.binary(module))
    directory = Path.expand(frontend)

    # Compiling them also compiles modules of the frontend's own, such as
    # ExNative.Frontend.KernelConditionals, which are not the library.
    for {module, payload} <- :ets.tab2list(ExpansionOracle) do
      :ets.delete_object(ExpansionOracle, {module, payload})

      if String.starts_with?(Atom.to_string(module), "Elixir.ExNative.Std."),
        do: :ets.insert(ExpansionOracle, {module, ExpansionOracle.relative(payload, directory <> "/", "frontend/")})
    end

    # A file can define more than its module, but never leave it out.
    for module <- modules,
        own = ExNative.Frontend.Stdlib.own(module),
        :ets.lookup(ExpansionOracle, own) == [],
        do: raise("#{inspect(own)} compiled but was not recorded")

    ExpansionOracle.write(out, [directory, File.cwd!()])

  ["summary", dir] ->
    recordings = dir |> Path.join("**/*.etf") |> Path.wildcard()

    {modules, definitions} =
      for path <- recordings,
          {_module, {:elixir_v1, info, _typespecs}} <- path |> File.read!() |> :erlang.binary_to_term(),
          reduce: {0, 0} do
        {modules, definitions} -> {modules + 1, definitions + length(info.definitions)}
      end

    IO.puts("#{length(recordings)} recordings, #{modules} modules, #{definitions} definitions")

  _ ->
    IO.puts(:stderr, """
    usage: elixir oracle.exs program FRONTEND ROOT PROGRAM OUT
           elixir oracle.exs stdlib FRONTEND OUT
           elixir oracle.exs summary DIR\
    """)

    System.halt(2)
end
