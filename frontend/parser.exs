Code.require_file("original_macro_evidence.exs", __DIR__)

defmodule ExNative.Frontend.Parser do
  @moduledoc """
  The frontend's parse of Elixir source, in place of `Code.string_to_quoted!/2`.

  The compiler names itself in `EXN_PARSER`, and the frontend parses with
  ExNative's own parser through it (`exn parsed`,
  crates/exnative-cli/src/parsed.rs): the same tree, the same warnings,
  emitted through Elixir's `:elixir.emit_warnings/3`, and for rejected
  source the same exception, raised through `:elixir_errors.parse_error/5`
  from the parser's `{meta, message, token}`, as `Code.string_to_quoted!/2`
  gives. Source the parser does not handle yet is reported as unsupported,
  never parsed some other way.

  Only a frontend run without the compiler, as some test harnesses run it,
  has no `EXN_PARSER` and parses with Elixir's parser.
  """

  alias ExNative.Frontend.OriginalMacroEvidence
  @sources {__MODULE__, :sources}

  defmodule MissingElse do
    @moduledoc false
    defexception [:file, :line, :column, :message]
  end

  @doc """
  The quoted form of `source`, as `Code.string_to_quoted!(source, options)`
  gives it. The options are the ones the frontend uses: `:file`,
  `:columns` and `:token_metadata`. Application source also receives
  ExNative's explicit fallback check before macro expansion.
  """
  def string_to_quoted!(source, options, kind \\ :library) when is_binary(source) do
    if Keyword.keys(options) -- [:file, :columns, :token_metadata] != [] or
         not is_boolean(Keyword.get(options, :columns, false)) or
         not is_boolean(Keyword.get(options, :token_metadata, false)) do
      raise ArgumentError, "unsupported parser options #{inspect(options)}"
    end

    require_else =
      case kind do
        :library -> false
        :application -> strict?()
        :project -> MapSet.member?(:persistent_term.get(@sources, MapSet.new()), Path.expand(options[:file]))
      end

    flags =
      if(Keyword.get(options, :columns, false), do: ["--columns"], else: []) ++
        if(Keyword.get(options, :token_metadata, false), do: ["--token-metadata"], else: []) ++
        if require_else, do: ["--require-else"], else: []

    case System.get_env("EXN_PARSER") do
      nil -> Code.string_to_quoted!(source, options)
      parser -> parse(parser, source, Keyword.get(options, :file, "nofile"), flags, options)
    end
  end

  defp strict?, do: System.get_env("EXN_ALLOW_MISSING_ELSE") != "1"

  # Mix uses the same workers for dependencies. Mark only the configured
  # sources of the root application(s) for checking as each file is parsed.
  def compile_project(compile) do
    if strict?() and System.get_env("EXN_PARSER") != nil do
      files =
        case Mix.Project.apps_paths() do
          nil -> sources()
          apps -> Enum.flat_map(apps, fn {app, path} ->
            Mix.Project.in_project(app, path, fn _ -> sources() end)
          end)
        end

      files = MapSet.new(files)
      :persistent_term.put(@sources, files)

      try do
        {{status, _}, trace} = captured = OriginalMacroEvidence.capture(compile)
        # A warm cache may come from a build with the opt-out. Validate
        # skipped files without replaying warnings or recording expansions.
        if status in [:ok, :noop] do
          for file <- Enum.sort(files), not OriginalMacroEvidence.parsed?(trace, file) do
            parse(System.fetch_env!("EXN_PARSER"), File.read!(file), file,
              ["--columns", "--require-else"], :cached)
          end
        end
        captured
      after
        :persistent_term.erase(@sources)
      end
    else
      OriginalMacroEvidence.capture(compile)
    end
  end

  defp sources do
    Mix.Project.config()
    |> Keyword.get(:elixirc_paths, ["lib"])
    |> Mix.Utils.extract_files([:ex])
    |> Enum.map(&Path.expand/1)
  end

  @doc """
  Compiles the file at `path` as `Code.compile_file/1` does, except that
  it parses the file with `string_to_quoted!/2`, in the compiler's parser
  options as Elixir's compiler does, and records the default arguments of
  the tree for the macro evidence of a captured compile
  (`ExNative.Frontend.OriginalMacroEvidence.parsed/2`). The file must
  exist: this raises `File.Error` where `Code.compile_file/1` raises
  `Code.LoadError`.
  """
  def compile_file(path) when is_binary(path) do
    compile_source(File.read!(path), path)
  end

  def compile_source(source, path) do
    file = Path.expand(path)
    options = [file: file] ++ Code.get_compiler_option(:parser_options)
    forms = string_to_quoted!(source, options)
    OriginalMacroEvidence.parsed(file, forms)
    Code.compile_quoted(forms, file)
  end

  defp parse(parser, source, file, flags, options) do
    # As in Code.string_to_quoted!/2, which raises here for bytes that are
    # not UTF-8; the error snippet reads the source as this charlist.
    chars = to_charlist(source)
    {status, value, warnings} = parsed(parser, source, flags)
    if options != :cached, do: :elixir.emit_warnings(warnings, file, options)

    case {status, value} do
      {:ok, quoted} ->
        quoted

      {:missing_else, {line, column, message}} ->
        raise MissingElse, file: file, line: line, column: column, message: message

      {:error, {meta, message, token}} ->
        :elixir_errors.parse_error(meta, file, message, token, {chars, 1, 1, 0})

      {:unsupported, reason} ->
        raise ArgumentError, "unsupported source for ExNative's parser: #{reason}"
    end
  end

  # The parser writes its term to a file, which arrives whole on every
  # host (see crates/exnative-cli/src/parsed.rs for a pipe that did not).
  defp parsed(parser, source, flags) do
    name = "exnative-parse-#{System.pid()}-#{System.unique_integer([:positive])}"
    path = Path.join(System.tmp_dir!(), name <> ".ex")
    out = Path.join(System.tmp_dir!(), name <> ".etf")
    File.write!(path, source, [:exclusive, :raw])

    try do
      arguments = ["parsed"] ++ flags ++ [path, out]

      case System.cmd(parser, arguments) do
        {_, 0} -> :erlang.binary_to_term(File.read!(out))
        {_, status} -> raise "#{parser} parsed exited with #{status}"
      end
    after
      File.rm(path)
      File.rm(out)
    end
  end
end
