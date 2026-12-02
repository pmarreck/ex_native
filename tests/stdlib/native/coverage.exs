# Fails unless every public function of ExNative's own standard library
# builds natively in some checked program, or is listed in pending.exs with
# the reason it does not yet. The BEAM differential (differential.exs) runs
# our source on BEAM, so it cannot show that a function compiles natively.
#
# A function counts as native when the compiler's reachability report for
# a native or actor build of one of the checked programs lists it as a
# definition it compiled (any $native specialization included) or as a call
# a native adapter served, or when Elixir's compiler inlines or rewrites
# calls to it into a function that counts (Map.keys/1 becomes maps:keys/1,
# Process.monitor/1 becomes erlang:monitor/2). Those programs' output is
# compared with BEAM's elsewhere in the suite.
#
# Usage: elixir coverage.exs FRONTEND_DIR PENDING_EXS REPORT.json...
#
# The check also fails when a pending function counts as native, so the
# list cannot go stale, and when it names a function no module exports.
[frontend, pending_path | reports] = System.argv()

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

  defp collection_arities(module) do
    {:docs_v1, _, _, _, _, _, docs} = Code.fetch_docs(module)

    arities =
      for {{:function, name, arity}, _, _, doc, metadata} <- docs,
          is_map(doc),
          declared <- (arity - Map.get(metadata, :defaults, 0))..arity,
          do: {name, declared}

    arities |> Enum.uniq() |> Enum.sort()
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
        functions = for name <- Map.keys(report["functions"]), do: String.replace(name, ~r/\$native\d+\//, "/")
        MapSet.union(names, MapSet.new(functions ++ Map.keys(report["adapters"])))
    end
  end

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

{pending, _binding} = Code.eval_file(pending_path)
names = NativeCoverage.native_names(reports)
modules = NativeCoverage.modules(frontend)

functions =
  for {module, exports} <- modules, {name, arity} <- exports,
      do: {NativeCoverage.label(module, name, arity), NativeCoverage.native?(names, module, name, arity)}

exported = MapSet.new(functions, &elem(&1, 0))
missing = for {label, false} <- functions, not Map.has_key?(pending, label), do: label
stale = for {label, true} <- functions, Map.has_key?(pending, label), do: label
unknown = for label <- Map.keys(pending), not MapSet.member?(exported, label), do: label

for label <- missing, do: IO.puts("  not native and not pending: #{label}")
for label <- stale, do: IO.puts("  pending but native, remove it from pending.exs: #{label}")
for label <- unknown, do: IO.puts("  pending names no exported function: #{label}")

native = Enum.count(functions, &elem(&1, 1))

for {module, exports} <- modules do
  built = Enum.count(exports, fn {name, arity} -> NativeCoverage.native?(names, module, name, arity) end)
  IO.puts("native #{inspect(module) |> String.trim_leading(":")}: #{built} of #{length(exports)} functions")
end

missing_collection =
  Enum.flat_map(NativeCoverage.collection_inventory(), fn {module, arities} ->
    missing = Enum.reject(arities, fn {name, arity} -> NativeCoverage.native?(names, module, name, arity) end)
    built = length(arities) - length(missing)
    IO.puts("pinned collection API #{inspect(module)}: #{built} of #{length(arities)} required arities build natively")
    for {name, arity} <- missing, do: NativeCoverage.label(module, name, arity)
  end)

for label <- missing_collection, do: IO.puts("  missing native comparison #{label}")

IO.puts("native coverage: #{native} of #{length(functions)} functions build natively, #{map_size(pending)} pending with reasons")
if missing != [] or stale != [] or unknown != [] or missing_collection != [], do: System.halt(1)
