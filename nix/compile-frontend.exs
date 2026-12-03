[frontend] = System.argv()

# Dependencies come before the scripts that require them. The CLI can then
# retain its existing script entry points for both source and packaged frontends.
files = [
  "default_macro_origins.exs",
  "original_macro_evidence.exs",
  "static_map_paths.exs",
  "capture.exs",
  "bindings.exs",
  "closures.exs",
  "enumerable_delegates.exs",
  "native_helper_selection.exs",
  "map_paths.exs",
  "stdlib.exs",
  "exchange.exs"
]

bootstrap = Path.join(frontend, "bootstrap")
File.mkdir!(bootstrap)

modules =
  Enum.flat_map(files, fn file ->
    [_ | _] = compiled = Code.require_file(file, frontend)

    for {module, bytecode} <- compiled do
      name = Atom.to_string(module)
      File.write!(Path.join(bootstrap, name <> ".beam"), bytecode, [:exclusive])
      name
    end
  end)

File.write!(Path.join(frontend, "load_bootstrap.exs"), """
for name <- #{inspect(modules, limit: :infinity)} do
  path = Path.join([__DIR__, "bootstrap", name])
  {:module, _} = :code.load_abs(String.to_charlist(path))
end
""", [:exclusive])

for file <- files do
  File.write!(Path.join(frontend, file), ~s[Code.require_file("load_bootstrap.exs", __DIR__)\n])
end
