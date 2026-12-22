Code.require_file("default_macro_origins.exs", __DIR__)
Code.require_file("original_macro_evidence.exs", __DIR__)
Code.require_file("parser.exs", __DIR__)

defmodule ExNative.Frontend.Stdlib do
  @moduledoc false
  alias ExNative.Frontend.{OriginalMacroEvidence, Parser}
  # Only the compatibility compiler and VM comparisons need private
  # names. The independent compiler reads the public declarations
  # directly. Never load a replacement for the VM's own Map or :lists.
  #
  # The packaged frontend's build compiles every module once and stores the
  # result in stdlib_compiled (store/0, nix/compile-stdlib.exs): a run then
  # loads the stored module instead of compiling it, which took 0.05 to
  # 0.25 s a module. A stored result stands only for the source it was
  # compiled from (same MD5); any other module, and every module when the
  # frontend runs from its sources, compiles as before. Its term chunks are
  # encoded deterministically, in the stored binary as in every rewritten
  # one: Elixir writes the checker chunk (ExCk) as a map whose encoding
  # follows the order the VM created its atoms, which differs from one
  # start to the next, so the bytes would differ between runs and builds
  # although the term is the same.

  @prefix "Elixir.ExNative.Std."
  @directory Path.join(__DIR__, "stdlib")
  @stored Path.join(__DIR__, "stdlib_compiled")
  @term_chunks [~c"Dbgi", ~c"Docs", ~c"ExCk", ~c"Attr", ~c"CInf"]

  # The application settings available to a standalone native entry before
  # its first call. Mix entries can also have project configuration values.
  def bootstrap_application_env do
    [
      elixir: [
        ansi_enabled: false,
        ansi_syntax_colors: [
          atom: :cyan,
          binary: :default_color,
          boolean: :magenta,
          charlist: :yellow,
          list: :default_color,
          map: :default_color,
          nil: :magenta,
          number: :yellow,
          string: :green,
          tuple: :default_color,
          variable: :light_cyan,
          call: :default_color,
          operator: :default_color
        ],
        check_endianness: true,
        dbg_callback: {Macro, :dbg, []},
        time_zone_database: Calendar.UTCOnlyTimeZoneDatabase
      ]
    ]
  end

  @doc "The rewritten BEAM of ExNative's own module, or nil."
  def binary(module) do
    case Map.fetch(sources(), module) do
      {:ok, path} -> compiled(module, path)
      :error -> nil
    end
  end

  @doc "ExNative's own module behind a public module, compiled and loaded, or nil."
  def own(module) do
    if binary(module), do: :persistent_term.get({__MODULE__, module, :defined})
  end

  defp private_name(module) do
    case Atom.to_string(module) do
      "Elixir." <> name -> String.to_atom(@prefix <> name)
      name -> String.to_atom(@prefix <> "Erlang." <> Macro.camelize(name))
    end
  end

  # A literal may already spell the private name, even in a pattern.
  # Select an unused spelling before the VM interns both as one atom.
  defp unused_name(name, text) do
    if String.contains?(text, "ExNative.Std." <> name) do
      unused_name("VmPrivate." <> name, text)
    else
      String.to_atom(@prefix <> name)
    end
  end

  # Keep line numbers and the complete body, including literal atoms.
  # Refuse a different declaration before asking the VM to compile it.
  def isolated_source(module) do
    {_, text} = isolated_definition(module)
    text
  end

  defp isolated_definition(module) do
    path = source(module)
    text = File.read!(path)
    declaration = "#{inspect(module)} do\n"
    size = byte_size(declaration)
    case :binary.split(text, "defmodule ", [:global]) do
      [prefix, <<^declaration::binary-size(^size), body::binary>>] ->
        # An atom declaration has different source metadata from an alias.
        # Preserve that distinction even when the VM needs a private name.
        @prefix <> suffix = Atom.to_string(private_name(module))
        private = unused_name(suffix, text)
        name = case Atom.to_string(module) do
          "Elixir." <> _ -> inspect(private)
          _ -> ":" <> inspect(Atom.to_string(private))
        end
        {private, prefix <> "defmodule #{name} do\n" <> body}
      _ ->
        raise ArgumentError, "expected one declaration of #{inspect(module)} in #{path}"
    end
  end

  @doc "Every public module ExNative's standard library provides."
  def provided, do: Map.keys(sources())

  @doc "The path of the source of ExNative's own module behind a public module."
  def source(module), do: Map.fetch!(sources(), module)

  def macro_origins(module), do: :persistent_term.get({__MODULE__, module, :macro_origins}, nil)

  # The frontend's directory, which a program's stack frames and source map
  # name `frontend`.
  def frontend_directory, do: Path.dirname(@directory)

  @doc """
  The source file of ExNative's own module behind a public module, relative
  to the root of ExNative's source tree, as native stack frames name it:
  frontend/stdlib/map.ex. Elixir records a module's file relative to the
  compiling VM's working directory, which is not an ancestor of the
  frontend, so it would name the frontend's absolute path, which differs
  between builds and machines.
  """
  def relative_file(module) do
    Path.join(["frontend", "stdlib", Path.relative_to(Map.fetch!(sources(), module), @directory)])
  end

  # stdlib/keyword.ex holds Keyword and stdlib/erlang/lists.ex holds :lists.
  defp sources do
    elixir =
      for path <- Path.wildcard(Path.join(@directory, "*.ex")) do
        module = path |> Path.basename(".ex") |> String.split(".") |> Enum.map_join(".", &Macro.camelize/1)
        {String.to_atom("Elixir." <> module), path}
      end

    erlang =
      for path <- Path.wildcard(Path.join([@directory, "erlang", "*.ex"])),
          do: {String.to_atom(Path.basename(path, ".ex")), path}

    Map.new(elixir ++ erlang)
  end

  defp compiled(module, path) do
    case :persistent_term.get({__MODULE__, module}, nil) do
      nil ->
        {defined, _binary, renamed, origins} = load_stored(module, path) || compile(module)
        :persistent_term.put({__MODULE__, module, :defined}, defined)
        :persistent_term.put({__MODULE__, module, :macro_origins}, origins)
        :persistent_term.put({__MODULE__, module}, renamed)
        renamed

      renamed ->
        renamed
    end
  end

  @doc """
  Compiles ExNative's own module behind a public module from its source,
  whatever is stored, and loads it: `{defined, binary, renamed, origins}`,
  the module the file defines, its BEAM with deterministic term chunks, the
  rewritten BEAM and the macro origins of its functions. A file must define
  exactly the module its name implies.
  """
  def compile(module) do
    path = source(module)
    {expected, text} = isolated_definition(module)
    # Our modules compile cleanly. A diagnostic would otherwise reach the
    # user as if it were about their program. Our parser parses them, once.
    {{compiled, trace}, diagnostics} =
      Code.with_diagnostics(fn ->
        OriginalMacroEvidence.capture(fn -> Parser.compile_source(text, path) end)
      end)

    if diagnostics != [] do
      details = Enum.map_join(diagnostics, "\n", &"#{&1.severity} at #{inspect(&1.position)}: #{&1.message}")
      raise ArgumentError, "#{path} must compile without diagnostics:\n" <> details
    end

    [{defined, binary}] = compiled

    if defined != expected do
      raise ArgumentError, "#{path} must define #{inspect(module)} as #{inspect(expected)}, got #{inspect(defined)}"
    end

    origins =
      trace
      |> OriginalMacroEvidence.from_project(defined, binary, path)
      |> OriginalMacroEvidence.by_function(defined)

    {defined, deterministic(binary), rename(binary, module), origins}
  end

  @doc """
  Compiles every module of ExNative's standard library and stores each in
  stdlib_compiled as `{md5, defined, binary, renamed, origins}`, `md5` the
  source's: the packaged frontend's build runs it once. Returns the
  modules stored.
  """
  def store do
    File.mkdir!(@stored)

    for module <- Enum.sort(provided()) do
      stored = Tuple.insert_at(compile(module), 0, :erlang.md5(File.read!(source(module))))
      File.write!(stored_path(module), :erlang.term_to_binary(stored, [:deterministic, compressed: 6]), [:exclusive])
      module
    end
  end

  @doc "What store/0 stored for a module, or nil."
  def stored(module) do
    case File.read(stored_path(module)) do
      {:ok, contents} -> :erlang.binary_to_term(contents)
      {:error, _} -> nil
    end
  end

  # The stored module, loaded, when it was compiled from the source at
  # path; nil when nothing is stored for it or the source has changed. A
  # stored module that fails to load is a broken build, never a reason to
  # compile instead.
  defp load_stored(module, path) do
    with {md5, defined, binary, renamed, origins} <- stored(module),
         ^md5 <- :erlang.md5(File.read!(path)) do
      case :code.load_binary(defined, String.to_charlist(path), binary) do
        {:module, ^defined} -> {defined, binary, renamed, origins}
        other -> raise ArgumentError, "the stored #{inspect(defined)} does not load: #{inspect(other)}"
      end
    else
      _ -> nil
    end
  end

  defp stored_path(module), do: Path.join(@stored, Atom.to_string(module) <> ".etf")

  # The BEAM with its term chunks encoded deterministically, each as
  # compressed as it was (the loader reads CInf only uncompressed); its code
  # is unchanged.
  defp deterministic(binary) do
    {:ok, _module, chunks} = :beam_lib.all_chunks(binary)
    chunks = for {id, data} <- chunks, do: if(id in @term_chunks, do: {id, reencode(data)}, else: {id, data})
    {:ok, rebuilt} = :beam_lib.build_module(chunks)
    rebuilt
  end

  defp reencode(<<131, 80, _::binary>> = data),
    do: :erlang.term_to_binary(:erlang.binary_to_term(data), [:deterministic, :compressed])

  defp reencode(data), do: :erlang.term_to_binary(:erlang.binary_to_term(data), [:deterministic])

  @doc "The public name of a module of ours; any other atom is unchanged."
  def public(atom) when is_atom(atom) do
    case Atom.to_string(atom) do
      @prefix <> "Erlang.StringParts" -> :string
      @prefix <> "Erlang.UriPaths" -> :uri_string
      @prefix <> "Erlang." <> name -> String.to_atom(Macro.underscore(name))
      @prefix <> name -> String.to_atom("Elixir." <> name)
      _other -> atom
    end
  end

  defp rename(binary, public) do
    {:ok, module, chunks} = :beam_lib.all_chunks(binary)
    {:ok, renamed} = :beam_lib.build_module(Enum.map(chunks, &rename_chunk(&1, {module, public})))
    renamed
  end

  # The atom table: a negative count means each name's length is in the
  # compact form, the only form OTP 28 writes.
  defp rename_chunk({~c"AtU8", <<count::signed-32, names::binary>>}, {module, public}) when count < 0 do
    renamed =
      for name <- decode_atoms(names, -count), into: <<>> do
        name = if name == Atom.to_string(module), do: Atom.to_string(public), else: name
        <<encode_length(byte_size(name))::binary, name::binary>>
      end

    {~c"AtU8", <<count::signed-32, renamed::binary>>}
  end

  # The literal table, uncompressed when its size field is zero.
  defp rename_chunk({~c"LitT", <<0::32, count::32, literals::binary>>}, module) do
    renamed =
      for literal <- decode_literals(literals, count), into: <<>> do
        encoded = :erlang.term_to_binary(rename_term(:erlang.binary_to_term(literal), module))
        <<byte_size(encoded)::32, encoded::binary>>
      end

    {~c"LitT", <<0::32, count::32, renamed::binary>>}
  end

  defp rename_chunk({id, data}, module) when id in @term_chunks,
    do: {id, :erlang.term_to_binary(rename_term(:erlang.binary_to_term(data), module), [:deterministic, :compressed])}

  defp rename_chunk(chunk, _module), do: chunk

  defp decode_atoms(<<>>, 0), do: []

  defp decode_atoms(data, count) do
    {length, rest} = decode_length(data)
    <<name::binary-size(^length), rest::binary>> = rest
    [name | decode_atoms(rest, count - 1)]
  end

  defp decode_length(<<byte, rest::binary>>) when Bitwise.band(byte, 0b1000) == 0,
    do: {Bitwise.bsr(byte, 4), rest}

  defp decode_length(<<byte, low, rest::binary>>) when Bitwise.band(byte, 0b10000) == 0,
    do: {Bitwise.bor(Bitwise.bsl(Bitwise.band(byte, 0b11100000), 3), low), rest}

  defp encode_length(length) when length < 16, do: <<Bitwise.bsl(length, 4)>>

  defp encode_length(length) when length < 2048,
    do: <<Bitwise.bor(Bitwise.band(Bitwise.bsr(length, 3), 0b11100000), 0b1000), Bitwise.band(length, 0xFF)>>

  defp decode_literals(<<>>, 0), do: []

  defp decode_literals(<<size::32, literal::binary-size(size), rest::binary>>, count),
    do: [literal | decode_literals(rest, count - 1)]

  # Only the declaration's temporary identity was introduced by the
  # compatibility compiler. Other atoms, including private-looking data,
  # retain their original values.
  defp rename_term(module, {module, public}), do: public
  defp rename_term(tuple, module) when is_tuple(tuple),
    do: tuple |> Tuple.to_list() |> rename_term(module) |> List.to_tuple()
  defp rename_term([head | tail], module),
    do: [rename_term(head, module) | rename_term(tail, module)]
  defp rename_term(map, module) when is_map(map),
    do: Map.new(:maps.to_list(map), fn {key, value} -> {rename_term(key, module), rename_term(value, module)} end)
  defp rename_term(other, _module), do: other
end
