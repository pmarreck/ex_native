# Records each alias reference pinned Elixir's compiler traces while Mix
# compiles a project and its dependencies, in the format of alias_oracle.exs,
# for the alias comparison. Mix keeps compiler tracers set before it runs:
#
#   ALIAS_TRACE_OUT=FILE ALIAS_TRACE_ROOTS="NAME=DIR ..." \
#     elixir -r alias_tracer.exs -S mix compile
#
# A source file under DIR is named NAME/RELATIVE_PATH (the longest DIR
# wins); files elsewhere are ignored. Every traced file is recorded as
# compiled whole ("*"). Pinned Elixir runs only in tests.

defmodule AliasTracer do
  @references :alias_tracer_references
  @files :alias_tracer_files

  def install do
    out = System.fetch_env!("ALIAS_TRACE_OUT")

    roots =
      System.fetch_env!("ALIAS_TRACE_ROOTS")
      |> String.split()
      |> Enum.map(fn pair ->
        [name, dir] = String.split(pair, "=", parts: 2)
        {name, Path.expand(dir) <> "/"}
      end)
      |> Enum.sort_by(fn {_, dir} -> -byte_size(dir) end)

    # The tables need an owner that outlives the process evaluating this
    # file: Mix runs and the at-exit handler writes after it has exited.
    parent = self()

    spawn(fn ->
      :ets.new(@references, [:named_table, :public, :bag])
      :ets.new(@files, [:named_table, :public, :set])
      send(parent, :tables)
      Process.sleep(:infinity)
    end)

    receive do
      :tables -> :ok
    end

    :persistent_term.put(__MODULE__, roots)
    Code.put_compiler_option(:tracers, [__MODULE__ | Code.get_compiler_option(:tracers)])
    System.at_exit(fn _status -> write(out) end)
  end

  # Code expanded from a `quote location: :keep` has the quote's file as
  # env.file, and caller code unquoted into it keeps the caller's positions,
  # so only references in the file the compiler is compiling are recorded
  # (the parallel compiler names it; mix.exs files compile outside it).
  def trace(event, env) do
    compiling = :erlang.get(:elixir_compiler_file)

    with true <- compiling in [:undefined, env.file],
         name when is_binary(name) <- name(env.file) do
      :ets.insert(@files, {name})

      case event do
        {:alias_reference, meta, module} ->
          # Quoted code kept with `location: :keep` carries the position of
          # the quote, in another file.
          if meta[:column] && !meta[:file] && !meta[:keep] do
            :ets.insert(@references, {name, meta[:line], meta[:column], Atom.to_string(module)})
          end

        _ ->
          :ok
      end
    end

    :ok
  end

  defp name(file) when is_binary(file) do
    Enum.find_value(:persistent_term.get(__MODULE__), fn {name, dir} ->
      if String.starts_with?(file, dir) do
        name <> "/" <> binary_part(file, byte_size(dir), byte_size(file) - byte_size(dir))
      end
    end)
  end

  defp name(_file), do: nil

  defp write(out) do
    compiled = for {name} <- :ets.tab2list(@files), do: Enum.join(["compiled", name, "*"], "\t")

    references =
      for {name, line, column, module} <- :ets.tab2list(@references) |> Enum.uniq(),
          do: Enum.join(["alias", name, line, column, module], "\t")

    File.write!(out, (compiled ++ references) |> Enum.sort() |> Enum.map(&[&1, "\n"]))
  end
end

AliasTracer.install()
