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
Code.require_file("coverage_helpers.exs", __DIR__)

[frontend, pending_path | reports] =
  case System.argv() do
    ["--require-collections" | reports] -> System.halt(NativeCoverage.require_collections(reports))
    ["--require-independent", module, fixture, report] ->
      System.halt(NativeCoverage.require_independent_module(module, fixture, report))
    arguments -> arguments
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
