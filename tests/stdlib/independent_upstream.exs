[source_dir, upstream, name] = System.argv()

{module, file, private_tests} =
  case name do
    "MapSet" ->
      {:MapSet, "map_set.ex", []}

    "Range" ->
      {:Range, "range.ex", []}

    "Version" ->
      {:Version, "version.ex", ["lexes specifications properly"]}

    "OptionParser" ->
      Code.require_file("option_parser_support.exs", __DIR__)
      StdlibOptionParserSupport.load(Path.dirname(source_dir))
      {:OptionParser, "option_parser.ex", []}
  end

Code.require_file(Path.join(source_dir, file))

owned = Module.concat([ExNative, Std, module])
functions = owned.__info__(:functions)

ExUnit.start(seed: 0)

upstream
|> File.read!()
|> Code.string_to_quoted!(file: upstream)
|> Macro.prewalk(fn
  {{:., _, [{:__aliases__, _, [:Code]}, :require_file]}, _, ["test_helper.exs", _]} ->
    :ok

  {:doctest, _, [{:__aliases__, _, [^module]}]} ->
    :ok

  {:test, _, [title | _]} = test ->
    if title in private_tests, do: :ok, else: test

  {:alias, _, [{:__aliases__, _, [:Version, :Parser]}]} ->
    :ok

  {{:., meta, [{:__aliases__, alias_meta, [^module]}, name]}, call_meta, args} = call
  when is_list(args) ->
    if {name, length(args)} in functions do
      {{:., meta, [{:__aliases__, alias_meta, [:ExNative, :Std, module]}, name]}, call_meta, args}
    else
      call
    end

  expression ->
    expression
end)
|> Code.compile_quoted(upstream)
