[lib, out | targets] = System.argv()
Code.require_file("static_calls.exs", __DIR__)

defmodule PrerequisiteStaticInventory do
  def run(lib, out, targets) do
    beams =
      for file <- Path.wildcard(Path.join([lib, "*", "ebin", "*.app"])),
          {:ok, [{:application, app, properties}]} <- [:file.consult(String.to_charlist(file))],
          module <- Keyword.fetch!(properties, :modules) do
        {app, module, Path.join(Path.dirname(file), "#{module}.beam")}
      end

    public = beams |> Enum.flat_map(&public_entries/1) |> Enum.uniq()

    graph =
      Map.new(
        Enum.flat_map(beams, fn {_, module, path} ->
          PrerequisiteStaticCalls.definitions(module, path)
        end)
      )

    write(out, "public-arities.tsv", ~w(app module kind name arity), Enum.map(public, &api_row/1))

    targets = MapSet.new(targets)

    roots =
      for {_, module, kind, function, arity} = api <- public,
          kind in [:function, :macro],
          MapSet.size(targets) == 0 or MapSet.member?(targets, inspect(module)),
          do: {api, root(module, kind, function, arity)}

    summaries =
      for {api, root} <- roots do
        {api, if(is_map_key(graph, root), do: external_paths(graph, root), else: :missing)}
      end

    rows =
      for {{app, module, kind, name, arity}, paths} <- summaries,
          paths != :missing,
          {target, caller, line, path} <- paths do
        {app, inspect(module), kind, name, arity, format(target), format(caller), line,
         Enum.map_join(path, " -> ", &format/1)}
      end

    write(
      out,
      "static-boundaries.tsv",
      ~w(app module kind name arity dependency caller line path),
      rows
    )

    missing = for {api, :missing} <- summaries, do: api_row(api)
    write(out, "no-abstract-root.tsv", ~w(app module kind name arity), missing)

    for {app, entries} <- Enum.group_by(public, &elem(&1, 0)) |> Enum.sort() do
      counts = Enum.frequencies_by(entries, &elem(&1, 2))
      modules = entries |> Enum.map(&elem(&1, 1)) |> Enum.uniq() |> length()

      IO.puts(
        "#{app}: #{modules} modules, #{length(entries)} documented entries #{inspect(counts)}"
      )
    end

    IO.puts(
      "#{length(rows)} call boundaries from #{length(roots)} public Elixir roots, #{length(missing)} without abstract code"
    )
  end

  defp public_entries({app, module, path}) do
    case Code.fetch_docs(path) do
      {:docs_v1, _, _, _, doc, _, entries} when doc != :hidden ->
        {:ok, {^module, [exports: exports]}} =
          :beam_lib.chunks(String.to_charlist(path), [:exports])

        for {{kind, name, arity}, _, _, member_doc, metadata} <- entries,
            kind in [:function, :macro, :callback, :macrocallback],
            is_map(member_doc),
            exported_arity <- (arity - Map.get(metadata, :defaults, 0))..arity do
          {_, compiled_name, compiled_arity} = root(module, kind, name, exported_arity)

          if kind in [:function, :macro] and {compiled_name, compiled_arity} not in exports do
            raise "documented export missing: #{inspect(module)}.#{name}/#{exported_arity}"
          end

          {app, module, kind, name, exported_arity}
        end

      {:docs_v1, _, _, _, :hidden, _, _} ->
        []

      {:error, :chunk_not_found} ->
        []

      error ->
        raise "reading docs for #{inspect(module)}: #{inspect(error)}"
    end
  end

  defp root(module, :macro, function, arity), do: {module, :"MACRO-#{function}", arity + 1}
  defp root(module, _, function, arity), do: {module, function, arity}
  defp api_row({app, module, kind, name, arity}), do: {app, inspect(module), kind, name, arity}

  defp external_paths(graph, root) do
    visit(graph, :queue.from_list([{root, [root]}]), MapSet.new([root]), %{})
    |> Map.values()
  end

  defp visit(graph, queue, seen, external) do
    case :queue.out(queue) do
      {:empty, _} ->
        external

      {{:value, {current, path}}, rest} ->
        {next, seen, external} =
          Enum.reduce(Map.fetch!(graph, current), {rest, seen, external}, fn
            {target, line}, {next, seen, calls} ->
              cond do
                MapSet.member?(seen, target) ->
                  {next, seen, calls}

                Map.has_key?(graph, target) ->
                  {:queue.in({target, [target | path]}, next), MapSet.put(seen, target), calls}

                true ->
                  calls =
                    Map.put_new_lazy(calls, target, fn ->
                      {target, current, line, Enum.reverse(path)}
                    end)

                  {next, seen, calls}
              end
          end)

        visit(graph, next, seen, external)
    end
  end

  defp format({module, name, arity}), do: "#{inspect(module)}.#{name}/#{arity}"

  defp write(out, filename, fields, rows) do
    File.open!(Path.join(out, filename), [:write, :utf8], fn file ->
      IO.puts(file, Enum.join(fields, "\t"))

      for row <- rows |> Enum.uniq() |> Enum.sort() do
        IO.puts(file, Enum.join(Tuple.to_list(row), "\t"))
      end
    end)
  end
end

PrerequisiteStaticInventory.run(lib, out, targets)
