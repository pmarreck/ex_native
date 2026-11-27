# Inventory what a compiled Mix project reaches outside its captured Elixir
# code, using the frontend's own reachability walk.
#
# Usage: elixir inventory.exs REACH_EXS BUILD_LIB_DIR Module.function/arity OUTPUT_DIR
#
# Roots are the entry and every application callback module, since the entry
# starts applications. Calls into modules without Elixir debug information in
# BUILD_LIB_DIR (the Elixir standard library, Erlang/OTP and Erlang
# dependencies) are external; calls through a runtime module value are
# dynamic.
[reach, lib, entry, out] = System.argv()
Code.require_file(reach)
alias ExNative.Frontend.Reach

modules =
  for path <- Path.wildcard(Path.join([lib, "*", "ebin", "*.beam"])),
      {:ok, {module, [debug_info: {:debug_info_v1, :elixir_erl, {:elixir_v1, info, _}}]}} <-
        [:beam_lib.chunks(String.to_charlist(path), [:debug_info])],
      into: %{} do
    app = path |> Path.dirname() |> Path.dirname() |> Path.basename()
    definitions = for {key, kind, _meta, clauses} <- info.definitions, into: %{}, do: {key, {kind, clauses}}
    {module, %{app: app, file: info.file, definitions: definitions}}
  end

[mf, arity] = String.split(entry, "/")
{entry_module, [entry_name]} = mf |> String.split(".") |> Enum.split(-1)
entry = {Module.concat(entry_module), String.to_atom(entry_name), String.to_integer(arity)}
Map.has_key?(modules, elem(entry, 0)) || raise "entry module has no debug information"

callbacks =
  for path <- Path.wildcard(Path.join([lib, "*", "ebin", "*.app"])),
      {:ok, [{:application, _, properties}]} <- [:file.consult(String.to_charlist(path))],
      {module, _args} <- [Keyword.get(properties, :mod)],
      Map.has_key?(modules, module),
      mfa <- Reach.public(module, modules),
      do: mfa

state = Reach.walk(modules, [entry | callbacks])
relative = fn {file, line} -> "#{Path.relative_to_cwd(file)}:#{line}" end

external =
  for {{m, f, a}, sites} <- state.external do
    kind = if String.starts_with?(Atom.to_string(m), "Elixir."), do: "elixir", else: "erlang"
    {kind, inspect(m), "#{f}/#{a}", length(sites), sites |> List.last() |> relative.()}
  end
  |> Enum.sort()

File.mkdir_p!(out)
rows = for {kind, m, fa, count, first} <- external, do: Enum.join([kind, m, fa, count, first], "\t")
File.write!(Path.join(out, "external.tsv"), Enum.join(["kind\tmodule\tfunction\tsites\tfirst_site" | rows], "\n") <> "\n")

dynamic =
  for %{caller: caller, function: {f, a}, file: file, line: line} <- Enum.reverse(state.dynamic),
      do: "#{inspect(caller)}\t#{f}/#{a}\t#{relative.({file, line})}"
File.write!(Path.join(out, "dynamic.tsv"), Enum.join(["caller\tfunction\tsite" | dynamic], "\n") <> "\n")

reached_definitions =
  Enum.count(state.seen, fn {m, f, a} -> Map.has_key?(modules[m].definitions, {f, a}) end)
all_definitions = modules |> Map.values() |> Enum.map(&map_size(&1.definitions)) |> Enum.sum()
apps = state.modules |> Enum.map(&modules[&1].app) |> Enum.frequencies()

summary = [
  "captured modules: #{map_size(modules)}",
  "reached modules: #{MapSet.size(state.modules)}",
  "captured definitions: #{all_definitions}",
  "reached definitions: #{reached_definitions}",
  "external functions: #{length(external)} across #{external |> Enum.map(&elem(&1, 1)) |> Enum.uniq() |> length()} modules",
  "dynamic call sites: #{length(state.dynamic)}",
  "generated functions reached: #{MapSet.size(state.generated)}",
  "reached modules by application: " <> (apps |> Enum.sort() |> Enum.map_join(", ", fn {a, n} -> "#{a}=#{n}" end))
]
File.write!(Path.join(out, "summary.txt"), Enum.join(summary, "\n") <> "\n")
IO.puts(Enum.join(summary, "\n"))
