defmodule NativeCoverage do
  def modules(frontend) do
    paths =
      Path.wildcard(Path.join([frontend, "stdlib", "*.ex"])) ++
        Path.wildcard(Path.join([frontend, "stdlib", "erlang", "*.ex"]))

    for path <- Enum.sort(paths), {module, _binary} <- Code.compile_file(path) do
      {public(module), module.__info__(:functions)}
    end
  end

  def collection_inventory do
    for module <- [Map, List, Enum, Enumerable, Stream] do
      arities = collection_arities(module)
      exports = MapSet.new(module.__info__(:functions))

      if arities == [] or not Enum.all?(arities, &MapSet.member?(exports, &1)) do
        raise "invalid documented collection inventory for #{inspect(module)}: #{inspect(arities)}"
      end

      {module, arities}
    end
  end

  defp collection_arities(Enumerable), do: Enumerable.__protocol__(:functions)

  defp collection_arities(module), do: documented_arities(module)

  defp documented_arities(module) do
    {:docs_v1, _, _, _, _, _, docs} = Code.fetch_docs(module)

    arities =
      for {{:function, name, arity}, _, _, doc, metadata} <- docs,
          is_map(doc),
          declared <- (arity - Map.get(metadata, :defaults, 0))..arity,
          do: {name, declared}

    arities |> Enum.uniq() |> Enum.sort()
  end

  def require_independent_module(module_name, fixture, report_path) do
    module = Module.concat([module_name])
    arities = documented_arities(module)
    true = arities != []
    report = report_path |> File.read!() |> JSON.decode!()
    entry = Map.fetch!(report, "entry")
    prefix = fixture <> "."
    true = String.starts_with?(entry, prefix)
    functions = Map.fetch!(report, "functions")
    paths = Map.to_list(functions) ++ Map.to_list(Map.fetch!(report, "adapters"))

    direct =
      for {name, [^entry | rest]} <- paths,
          rest != [],
          Enum.all?(Enum.drop(rest, -1), &String.starts_with?(&1, prefix)),
          label = normalize(name),
          label == normalize(List.last(rest)),
          into: MapSet.new(), do: label

    missing =
      for {name, arity} <- arities, not native?(direct, module, name, arity),
          do: "missing direct native comparison #{label(module, name, arity)}"

    erlang = for name <- Map.keys(functions), String.match?(name, ~r/^[a-z]/),
                 do: "#{entry} executes Erlang library definition #{name}"

    failures = missing ++ erlang ++ original_failures(report_path)
    Enum.each(failures, &IO.puts/1)

    if failures == [] do
      IO.puts("#{module_name}: #{length(arities)} public arities reached directly with clean native provenance")
      0
    else
      1
    end
  end

  # The name the compiler's reports use: Map for ExNative.Std.Map, lists
  # for ExNative.Std.Erlang.Lists.
  def public(module) do
    case Atom.to_string(module) do
      "Elixir.ExNative.Std.Erlang." <> name -> String.to_atom(Macro.underscore(name))
      "Elixir.ExNative.Std." <> name -> String.to_atom("Elixir." <> name)
    end
  end

  def label(module, name, arity), do: "#{inspect(module) |> String.trim_leading(":")}.#{name}/#{arity}"

  def native_names(reports) do
    for path <- reports, reduce: MapSet.new() do
      names ->
        report = JSON.decode!(File.read!(path))
        functions = for name <- Map.keys(report["functions"]), do: normalize(name)
        MapSet.union(names, MapSet.new(functions ++ Map.keys(report["adapters"])))
    end
  end

  defp normalize(label), do: String.replace(label, ~r/\$native\d+\//, "/")

  def native?(names, module, name, arity) do
    MapSet.member?(names, label(module, name, arity)) or
      case :elixir_rewrite.inline(module, name, arity) do
        {target, target_name} -> MapSet.member?(names, label(target, target_name, arity))
        false -> false
      end or
      case rewritten(module, name, arity) do
        {target, target_name, target_arity} -> MapSet.member?(names, label(target, target_name, target_arity))
        nil -> false
      end
  end

  def require_collections(reports) do
    if reports == [], do: raise(ArgumentError, "supply reports from native BEAM comparisons")
    names = native_names(reports)
    inventory = collection_inventory()

    missing = for {module, arities} <- inventory, {name, arity} <- arities,
                  not native?(names, module, name, arity),
                  do: "missing native comparison #{label(module, name, arity)}"
    failures = missing ++ Enum.flat_map(reports, &original_failures/1)
    Enum.each(failures, &IO.puts/1)

    if failures == [] do
      total = Enum.sum_by(inventory, fn {_module, arities} -> length(arities) end)
      IO.puts("Verified #{total} collection arities and zero original code across #{length(reports)} native reports")
      0
    else
      1
    end
  end

  defp original_failures(path) do
    report = JSON.decode!(File.read!(path))
    entry = Map.fetch!(report, "entry")
    true = is_binary(entry) and entry != ""

    whole =
      for {origin, names} <- evidence_map!(report, "original"), name <- evidence_list!(names),
          do: "#{entry} reaches original definition #{origin} #{name}"

    macro =
      for {owner, origins} <- evidence_map!(report, "original_macro_expansions"),
          {origin, count} <- evidence_map!(origins),
          do: "#{entry} reaches original macro #{origin} in #{owner} (#{positive_count!(count)} expansions)"

    unknown =
      for owner <- evidence_list!(Map.fetch!(report, "unmeasured_macro_functions")),
          do: "#{entry} has unmeasured macro expressions in #{owner}"

    whole ++ macro ++ unknown
  end

  defp evidence_map!(report, field), do: evidence_map!(Map.fetch!(report, field))
  defp evidence_map!(map) when is_map(map), do: Map.to_list(map)
  defp evidence_map!(other), do: raise(ArgumentError, "invalid provenance map #{inspect(other)}")

  defp evidence_list!(values) when is_list(values) do
    if Enum.all?(values, &is_binary/1), do: values, else: raise(ArgumentError, "invalid definition names")
  end

  defp evidence_list!(other), do: raise(ArgumentError, "invalid provenance array #{inspect(other)}")

  defp positive_count!(count) when is_integer(count) and count > 0, do: count
  defp positive_count!(other), do: raise(ArgumentError, "invalid macro expansion count #{inspect(other)}")

  # What Elixir's compiler rewrites a call into, arguments included:
  # Process.monitor/1 becomes erlang:monitor(process, pid).
  defp rewritten(module, name, arity) do
    arguments = for index <- 1..arity//1, do: {:"argument#{index}", [], nil}

    case :elixir_rewrite.rewrite(module, [], name, [], arguments) do
      {{:., _, [^module, ^name]}, _, _} -> nil
      {{:., _, [target, target_name]}, _, target_arguments} when is_atom(target) -> {target, target_name, length(target_arguments)}
      _other -> nil
    end
  end
end
