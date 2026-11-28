# Checks ExNative's own standard library (decision 0010,
# docs/plan_context/own-stdlib.md) against the modules it replaces, on BEAM:
#
# - API (decision 4): an Elixir module of ours exports exactly the functions
#   the replaced module exports. An Erlang module of ours exports every
#   function Erlang documents, and nothing the replaced module does not
#   export; hidden internal exports, such as the reverse merges that
#   lists:sort/1 uses, may be left out, so calling one is a compile error.
# - Behavior: deterministic calls over valid and malformed input return equal
#   values, or raise the same exception module with the same message. Only a
#   FunctionClauseError's message may differ, since it names the function
#   that had no matching clause, which may be one of our helpers
#   (decision 3). Calls outside a function's documented contract, such as a
#   sort comparator that is not an ordering, are reported but not required to
#   agree.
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

# Stands in for ExNative's native intrinsic, which raises badarg reported with
# the given argument lines, as Elixir reports a built-in function's.
defmodule :exnative_bif do
  def argument_error(""), do: raise(ArgumentError, "argument error")
  def argument_error(details), do: raise(ArgumentError, "errors were found at the given arguments:\n\n" <> details)
end

defmodule StdlibDifferential do
  # Mutations for the control run: each source change must be detected.
  @controls %{
    "keyword.ex" =>
      {"defp truthy?(value), do: value != nil and value != false", "defp truthy?(value), do: value != nil"},
    "integer.ex" => {"do: remainder + divisor,", "do: remainder - divisor,"},
    "lists.ex" =>
      {"do: :erlang.element(n, entry) == key", "do: :erlang.element(n, entry) === key"}
  }

  def load(frontend, control?) do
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

  def difference?(same, same), do: false
  def difference?({:raised, FunctionClauseError, _}, {:raised, FunctionClauseError, _}), do: false
  def difference?(_ours, _theirs), do: true

  # The functions ours must export, and those it may.
  defp api(theirs) do
    case Atom.to_string(theirs) do
      "Elixir." <> _ ->
        functions = theirs.__info__(:functions)
        {functions, functions}

      _erlang ->
        {:docs_v1, _, _, _, _, _, docs} = Code.fetch_docs(theirs)
        documented = for {{:function, name, arity}, _, _, doc, _} <- docs, doc != :hidden, do: {name, arity}
        {documented, theirs.module_info(:exports) -- [module_info: 0, module_info: 1]}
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
        {name, args, contract} =
          case call do
            {name, args} -> {name, args, :documented}
            {name, args, :outside_contract} -> {name, args, :outside}
          end

        mine = outcome(fn -> apply(ours, name, args) end, ours, theirs)
        original = outcome(fn -> apply(theirs, name, args) end, ours, theirs)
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
