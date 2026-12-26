[frontend] = System.argv()

# Dependencies come before the scripts that require them. The CLI can then
# retain its existing script entry points for both source and packaged frontends.
shared_files = [
  "default_macro_origins.exs",
  "original_macro_evidence.exs",
  "static_map_paths.exs",
  "parser.exs",
  "capture.exs",
  "bindings.exs",
  "closures.exs",
  "enumerable_delegates.exs",
  "native_helper_catalog.exs",
  "native_helper_selection.exs",
  "map_paths.exs",
  "derived_inspect.exs",
  "stdlib.exs",
  "exchange.exs",
  "work.exs"
]

project_files = [
  "reach.exs",
  "erlang_shapes.exs",
  "erlang_patterns.exs",
  "erlang.exs",
  "runtime_config.exs",
  "parallel_compiler_report.exs",
  "parallel_compiler_worker.exs",
  "parallel_compiler_loop.exs",
  "parallel_compiler.exs",
  "project.exs"
]

compile_layer = fn files, directory, loader ->
  bootstrap = Path.join(frontend, directory)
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

  File.write!(Path.join(frontend, loader), """
  for name <- #{inspect(modules, limit: :infinity)} do
    path = Path.join([__DIR__, #{inspect(directory)}, name])
    {:module, _} = :code.load_abs(String.to_charlist(path))
  end
  """, [:exclusive])
end

compile_layer.(shared_files, "bootstrap", "load_bootstrap.exs")
# The shared layer is already loaded during packaging. Keep the project
# modules in their own layer so single-file compilation does not load them.
compile_layer.(project_files, "project_bootstrap", "load_project_bootstrap.exs")

for file <- shared_files do
  File.write!(Path.join(frontend, file), ~s[Code.require_file("load_bootstrap.exs", __DIR__)\n])
end

File.write!(Path.join(frontend, "project.exs"), """
Code.require_file("load_bootstrap.exs", __DIR__)
Code.require_file("load_project_bootstrap.exs", __DIR__)
""")
