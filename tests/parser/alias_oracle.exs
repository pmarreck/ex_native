# Records the module each alias written in a corpus file names, as pinned
# Elixir's compiler resolves it: the compiler traces every written alias as
# {:alias_reference, meta, module}. ExNative's parser resolves aliases on its
# own (crates/exnative-syntax/src/aliases.rs); the alias comparison checks it
# against this record. Pinned Elixir runs only in tests.
#
#   elixir alias_oracle.exs OUT NAME=DIR...
#
# Each file is compiled on its own: its top-level `defmodule`, `defprotocol`,
# `defimpl`, `alias`, `require` and `import` forms only, so script code never
# runs. Modules it defines are purged afterwards, so files that define the
# same module names do not interfere. Each file compiles in a process of its
# own, so compile-time code that exits or kills its process (or runs longer
# than a minute) only skips that file. A file defining a module that is
# already loaded (this recorder, or a library module) is skipped before it
# compiles: replacing and purging running code would kill the recorder. A file
# that fails to parse or compile is recorded as skipped, with the reason.
# Output lines, sorted:
#
#   compiled PATH INDEX,...        the top-level forms compiled
#   alias PATH LINE COLUMN MODULE  a traced reference (meta with a column)
#   call PATH LINE COLUMN MODULE   a remote call, at the called name
#   struct PATH LINE COLUMN MODULE a struct expansion, at its `%`
#   module PATH LINE 0 MODULE      a module defined, at its defmodule's line
#   skipped PATH REASON

defmodule AliasOracle do
  @table :alias_oracle
  @forms [:defmodule, :defprotocol, :defimpl, :alias, :require, :import]

  def main([out | roots]) when roots != [] do
    :ets.new(@table, [:named_table, :public, :bag])
    Code.put_compiler_option(:ignore_module_conflict, true)
    Code.put_compiler_option(:no_warn_undefined, :all)
    Code.put_compiler_option(:tracers, [__MODULE__])

    lines =
      for corpus <- roots,
          [name, root] = String.split(corpus, "=", parts: 2),
          path <- files(root),
          line <- record(name, root, path),
          do: line

    File.write!(out, lines |> Enum.sort() |> Enum.map(&[&1, "\n"]))
  end

  def main(_) do
    IO.puts(:stderr, "usage: elixir alias_oracle.exs OUT NAME=DIR...")
    System.halt(1)
  end

  defp files(root) do
    Path.wildcard(Path.join(root, "**/*.{ex,exs,exn}"))
    |> Enum.map(&Path.relative_to(&1, root))
    |> Enum.sort()
  end

  def trace(event, env) do
    with {kind, meta, module} <- site(event, env),
         true <- env.file == :persistent_term.get(@table),
         true <- meta[:column] && !meta[:file] && !meta[:keep] do
      :ets.insert(@table, {{kind, meta[:line], meta[:column]}, module})
    end

    :ok
  end

  defp site({:alias_reference, meta, module}, _env), do: {"alias", meta, module}
  defp site({:remote_function, meta, module, _, _}, _env), do: {"call", meta, module}
  defp site({:remote_macro, meta, module, _, _}, _env), do: {"call", meta, module}
  defp site({:struct_expansion, meta, module, _}, _env), do: {"struct", meta, module}
  # A module defined, at the line of its defmodule (no column is known).
  defp site({:on_module, _, _}, env), do: {"module", [line: env.line, column: 0], env.module}
  defp site(_event, _env), do: nil

  defp record(corpus, root, relative) do
    name = Path.join(corpus, relative)
    file = Path.join(root, relative)

    with {:ok, quoted} <- parse(file),
         indices = selected(quoted),
         :ok <- compile(quoted, indices, file) do
      aliases =
        for {{kind, line, column}, module} <- :ets.tab2list(@table) |> Enum.uniq() do
          Enum.join([kind, name, line, column, inspect_module(module)], "\t")
        end

      [Enum.join(["compiled", name, Enum.join(indices, ",")], "\t") | aliases]
    else
      {:skip, reason} -> [Enum.join(["skipped", name, reason], "\t")]
    end
  end

  defp parse(file) do
    case Code.string_to_quoted(File.read!(file), file: file, columns: true) do
      {:ok, quoted} -> {:ok, quoted}
      {:error, _} -> {:skip, "parse error"}
    end
  end

  defp forms({:__block__, _, forms}), do: forms
  defp forms(form), do: [form]

  defp selected(quoted) do
    for {{name, _, args}, index} <- Enum.with_index(forms(quoted)),
        name in @forms and is_list(args),
        do: index
  end

  defp compile(_quoted, [], _file), do: {:skip, "no module or directive forms"}

  defp compile(quoted, indices, file) do
    forms = forms(quoted)

    loaded =
      for index <- indices,
          {:defmodule, _, [{:__aliases__, _, segments}, _]} <- [Enum.at(forms, index)],
          Enum.all?(segments, &is_atom/1),
          module = Module.concat(segments),
          :code.is_loaded(module) != false,
          do: module

    if loaded == [], do: compile_forms(forms, indices, file), else: {:skip, "defines a loaded module"}
  end

  defp compile_forms(forms, indices, file) do
    block = {:__block__, [], Enum.map(indices, &Enum.at(forms, &1))}
    :ets.delete_all_objects(@table)
    :persistent_term.put(@table, file)

    parent = self()

    {pid, monitor} =
      spawn_monitor(fn ->
        {result, _diagnostics} =
          Code.with_diagnostics(fn ->
            try do
              {:ok, Code.compile_quoted(block, file)}
            rescue
              error -> {:skip, error.__struct__ |> inspect()}
            catch
              kind, _ -> {:skip, Atom.to_string(kind)}
            end
          end)

        send(parent, {self(), result})
      end)

    result =
      receive do
        {^pid, result} ->
          Process.demonitor(monitor, [:flush])
          result

        {:DOWN, ^monitor, :process, _, reason} ->
          {:skip, "process exited: #{inspect(reason)}"}
      after
        60_000 ->
          Process.exit(pid, :kill)
          {:skip, "timeout"}
      end

    case result do
      {:ok, modules} ->
        for {module, _} <- modules do
          :code.purge(module)
          :code.delete(module)
          :code.purge(module)
        end

        :ok

      skip ->
        skip
    end
  end

  # `Elixir.Foo.Bar` for an alias, the plain name for any other atom.
  defp inspect_module(module), do: Atom.to_string(module)
end

AliasOracle.main(System.argv())
