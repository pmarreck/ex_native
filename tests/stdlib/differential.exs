# Checks ExNative's own standard library (decision 0010,
# docs/plan_context/own-stdlib.md) against the modules it replaces, on BEAM:
#
# - API (decision 4): a module of ours exports every function the replaced
#   module documents, and nothing the replaced module does not export.
#   Hidden exports are internal and may be left out, so calling one is a
#   compile error, except, in an Elixir module, those that the module's own
#   macros expand into, such as Config.__env__!/0 from config_env/0, which
#   programs call without naming them.
# - Behavior: deterministic calls over valid and malformed input return equal
#   values, or raise the same exception module with the same message. Only a
#   FunctionClauseError's message may differ, since it names the function
#   that had no matching clause, which may be one of our helpers
#   (decision 3). Calls outside a function's documented contract, such as a
#   sort comparator that is not an ordering, are reported but not required to
#   agree. A call with a setup function runs each side in a fresh process
#   after it, and its observer's view of the process afterwards, such as
#   Config's process dictionary or the messages a timer sends, must agree
#   too. Its arguments may be a function of the module under test, built
#   in that process, and a normalizer may replace values that differ on
#   every run, such as references. A process that dies reports its reason.
#
# Each provided module needs a generator in calls/, named for the module,
# so a new module cannot go unchecked.
#
# Usage: elixir differential.exs FRONTEND_DIR [--control]
#
# With --control, deliberately changed copies of our code are checked, and the
# run must report differences.
[frontend | flags] = System.argv()
control? = flags == ["--control"]
Code.require_file("option_parser_support.exs", __DIR__)

# Stands in for ExNative's native intrinsic, which raises badarg reported with
# the given argument lines, as Elixir reports a built-in function's.
defmodule :exnative_bif do
  def argument_error(""), do: raise(ArgumentError, "argument error")
  def argument_error(details), do: raise(ArgumentError, "errors were found at the given arguments:\n\n" <> details)

  def keysort_first(list, fallback), do: fallback.(list)
  def map_update(map, key, callback, fallback), do: fallback.(map, key, callback)
  def replace_present_key(key, value, map), do: :maps.update(key, value, map)

  def enumerable_count(source, map, range), do: enumerable_call(source, :count, [], map, range)
  def enumerable_member(source, value, map, range), do: enumerable_call(source, :member?, [value], map, range)
  def enumerable_reduce(source, command, reducer, map, range, _stream), do: enumerable_call(source, :reduce, [command, reducer], map, range)
  def enumerable_slice(source, map, range), do: enumerable_call(source, :slice, [], map, range)

  def enumerable_function_reduce(source, command, reducer, _resource, _iterate, _unfold),
    do: source.(command, reducer)

  def on_error(body, cleanup) do
    body.()
  catch
    kind, reason ->
      cleanup.()
      :erlang.raise(kind, reason, __STACKTRACE__)
  end

  defp enumerable_call(%Range{} = source, _name, args, _map, range), do: apply(range, [source | args])

  defp enumerable_call(%{__struct__: tag} = source, name, args, _map, _range) when is_atom(tag),
    do: apply(Enumerable, name, [source | args])

  defp enumerable_call(source, _name, args, map, _range), do: apply(map, [source | args])
end

defmodule StdlibDifferential do
  # Mutations for the control run: each source change must be detected.
  @controls %{
    "base.ex" => {"def encode16(data), do: encode16(data, [])", "def encode16(data), do: encode16(data, case: :lower)"},
    "range.ex" => {"false -> div(last - first, step) + 1", "false -> div(last - first, step) + 2"},
    "map_set.ex" => {"def size(%MapSet{map: map}), do: map_size(map)", "def size(%MapSet{map: map}), do: map_size(map) + 1"},
    "option_parser.ex" => {"do: OptionParserArgv.split(text)", "do: OptionParserArgv.split(<<text::binary, \" extra\">>)"},
    "option_parser.parse_error.ex" => {"do: message", "do: <<\"invalid: \", message::binary>>"},
    "version.ex" => {"defp order(_, _), do: :eq", "defp order(_, _), do: :lt"},
    "version.invalid_version_error.ex" => {"invalid version:", "unknown version:"},
    "version.invalid_requirement_error.ex" => {"invalid requirement:", "unknown requirement:"},
    "string.chars.version.ex" => {"do: Version.to_string(version)", "do: <<\"v\", Version.to_string(version)::binary>>"},
    "string.chars.version.requirement.ex" => {"do: source", "do: <<\"> \", source::binary>>"},
    "base64.ex" => {"do: ?A + value", "do: ?B + value"},
    "queue.ex" => {"def new, do: {[], []}", "def new, do: {[:changed], []}"},
    "proplists.ex" => {"do: get_value(key, properties, :undefined)", "do: get_value(key, properties, :changed)"},
    "orddict.ex" => {"def size(dictionary), do: length(dictionary)", "def size(dictionary), do: length(dictionary) + 1"},
    "ordsets.ex" => {"def size(set), do: length(set)", "def size(set), do: length(set) + 1"},
    "enumerable.ex" => {"def count(list) when is_list(list), do: {:ok, length(list)}",
                        "def count(list) when is_list(list), do: {:ok, length(list) + 1}"},
    "keyword.ex" =>
      {"defp truthy?(value), do: value != nil and value != false", "defp truthy?(value), do: value != nil"},
    "config.ex" => {"      else: value2", "      else: value1"},
    "integer.ex" => {"do: remainder + divisor,", "do: remainder - divisor,"},
    "list.ex" => {"  def first(list), do: first(list, nil)", "  def first(list), do: first(list, :wrong)"},
    "logger.app.ex" => {"def stop, do: Application.stop(:logger)", "def stop, do: :ok"},
    "map.ex" => {"{:ok, value1} -> merge_with(rest, :maps.put(key, fun.(key, value1, value2), merged), fun)",
                 "{:ok, value1} -> merge_with(rest, :maps.put(key, fun.(key, value2, value1), merged), fun)"},
    "process.ex" => {"defp nillify(:undefined), do: nil", "defp nillify(:undefined), do: :undefined"},
    "timer.ex" => {"def minutes(minutes), do: 60_000 * minutes", "def minutes(minutes), do: 60_001 * minutes"},
    "lists.ex" =>
      {"do: :erlang.element(n, entry) == key", "do: :erlang.element(n, entry) === key"}
  }

  def load(frontend, control?) do
    StdlibOptionParserSupport.load(frontend)
    elixir = Path.wildcard(Path.join([frontend, "stdlib", "*.ex"]))
    erlang = Path.wildcard(Path.join([frontend, "stdlib", "erlang", "*.ex"]))
    for path <- Enum.sort(elixir ++ erlang), {module, _binary} <- compile(path, control?), do: module
  end

  defp compile(path, false), do: Code.compile_file(path)

  defp compile(path, true) do
    source = File.read!(path)

    case Map.fetch(@controls, Path.basename(path)) do
      {:ok, {from, to}} ->
        true = String.contains?(source, from)
        Code.compile_string(String.replace(source, from, to, global: false), path)

      :error ->
        Code.compile_file(path)
    end
  end

  def public(module) do
    case Atom.to_string(module) do
      "Elixir.ExNative.Std.Erlang." <> name -> String.to_atom(Macro.underscore(name))
      "Elixir.ExNative.Std." <> name -> String.to_atom("Elixir." <> name)
    end
  end

  def outcome(fun, ours, theirs) do
    try do
      {:ok, fun.()}
    rescue
      error -> {:raised, error.__struct__, String.replace(Exception.message(error), inspect(ours), inspect(theirs))}
    end
  end

  defp run(module, name, args, nil, ours, theirs), do: outcome(fn -> apply(module, name, args) end, ours, theirs)

  # A stateful call runs in a fresh process, after its setup, and reports
  # what its observer sees afterwards. The process has exited before the
  # next call starts, so a name it registered is free again.
  defp run(module, name, args, spec, ours, theirs) do
    parent = self()

    {pid, monitor} =
      spawn_monitor(fn ->
        spec.setup.()
        args = if is_function(args, 1), do: args.(module), else: args
        result = outcome(fn -> apply(module, name, args) end, ours, theirs)
        observed = if is_function(spec.observe, 1), do: spec.observe.(result), else: spec.observe.()
        normalize = Map.get(spec, :normalize, &Function.identity/1)
        send(parent, {self(), normalize.({result, observed})})
      end)

    receive do
      {^pid, value} ->
        receive do
          {:DOWN, ^monitor, :process, ^pid, _reason} -> value
        end

      {:DOWN, ^monitor, :process, ^pid, reason} ->
        {:died, reason}
    end
  end

  def difference?({:invalid_observation, _}, _), do: true
  def difference?(_, {:invalid_observation, _}), do: true
  def difference?(same, same), do: false
  def difference?({{:raised, FunctionClauseError, _}, state}, {{:raised, FunctionClauseError, _}, state}), do: false
  def difference?({:raised, FunctionClauseError, _}, {:raised, FunctionClauseError, _}), do: false
  def difference?(_ours, _theirs), do: true

  # The functions ours must export, and those it may.
  defp api(theirs) do
    Code.ensure_loaded!(theirs)
    {:docs_v1, _, _, _, _, _, docs} = Code.fetch_docs(theirs)

    # A documentation entry covers the arities its default arguments add.
    hidden =
      for {{:function, name, arity}, _, _, :hidden, meta} <- docs,
          shorter <- (arity - Map.get(meta, :defaults, 0))..arity,
          do: {name, shorter}

    exported =
      case Atom.to_string(theirs) do
        "Elixir." <> _ -> theirs.__info__(:functions)
        _erlang -> theirs.module_info(:exports) -- [module_info: 0, module_info: 1]
      end

    required = (exported -- hidden) ++ Enum.filter(hidden, &(&1 in macro_calls(theirs)))
    {Enum.uniq(required), exported}
  end

  defp expand_alias({:__aliases__, _, parts}) when is_list(parts), do: Module.concat(parts)
  defp expand_alias(module), do: module

  # The module's own functions that expanding its macros calls.
  defp macro_calls(theirs) do
    macros = if function_exported?(theirs, :__info__, 1), do: theirs.__info__(:macros), else: []
    env = %{__ENV__ | requires: [theirs | __ENV__.requires]}

    for {name, arity} <- macros, reduce: [] do
      calls ->
        args = for index <- 1..arity//1, do: Macro.var(:"argument#{index}", nil)
        expanded = Macro.expand_once({{:., [], [theirs, name]}, [], args}, env)

        {_, found} =
          Macro.prewalk(expanded, calls, fn
            {{:., _, [module, function]}, _, call_args} = node, found when is_list(call_args) ->
              if expand_alias(module) == theirs,
                do: {node, [{function, length(call_args)} | found]},
                else: {node, found}

            node, found ->
              {node, found}
          end)

        found
    end
  end

  defp generator(theirs) do
    name = theirs |> inspect() |> String.trim_leading(":") |> Macro.underscore()
    path = Path.join([__DIR__, "calls", name <> ".exs"])
    if not File.regular?(path), do: raise("no call generator #{path} for #{inspect(theirs)}")
    [{generator, _binary}] = Code.require_file(path)
    generator
  end

  def check(ours) do
    theirs = public(ours)
    {required, allowed} = api(theirs)
    exported = ours.__info__(:functions)
    missing = Enum.sort(required -- exported)
    extra = Enum.sort(exported -- allowed)
    IO.puts("api #{inspect(theirs)}: #{length(required)} functions, #{length(missing)} missing, #{length(extra)} extra")
    for {name, arity} <- missing, do: IO.puts("  missing #{name}/#{arity}")
    for {name, arity} <- extra, do: IO.puts("  extra #{name}/#{arity}")

    counts =
      Enum.reduce(generator(theirs).calls(), %{calls: 0, differences: 0, outside: 0, outside_differences: 0}, fn call, counts ->
        {name, args, contract, state} =
          case call do
            {name, args} -> {name, args, :documented, nil}
            {name, args, :outside_contract} -> {name, args, :outside, nil}
            {name, args, %{setup: _, observe: _} = spec} -> {name, args, :documented, spec}
          end

        mine = run(ours, name, args, state, ours, theirs)
        original = run(theirs, name, args, state, ours, theirs)
        differs? = difference?(mine, original)

        case contract do
          :documented ->
            if differs? and counts.differences < 20 do
              IO.puts("  #{name}#{inspect(args, limit: 6)}\n    ours:     #{inspect(mine)}\n    original: #{inspect(original)}")
            end

            %{counts | calls: counts.calls + 1, differences: counts.differences + if(differs?, do: 1, else: 0)}

          :outside ->
            %{counts | outside: counts.outside + 1, outside_differences: counts.outside_differences + if(differs?, do: 1, else: 0)}
        end
      end)

    IO.puts("behavior #{inspect(theirs)}: #{counts.calls} calls, #{counts.differences} differences")

    if counts.outside > 0 do
      IO.puts("outside the contract #{inspect(theirs)}: #{counts.outside} calls, #{counts.outside_differences} differ")
    end

    {length(missing) + length(extra), counts.differences}
  end
end

modules = StdlibDifferential.load(frontend, control?)

{api, behavior} =
  for module <- modules, reduce: {0, 0} do
    {api, behavior} ->
      {missing, differences} = StdlibDifferential.check(module)
      {api + missing, behavior + differences}
  end

IO.puts("stdlib: #{length(modules)} modules, #{api} API differences, #{behavior} behavior differences")
