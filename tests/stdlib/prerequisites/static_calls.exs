defmodule PrerequisiteStaticCalls do
  def definitions(module, path) do
    case :beam_lib.chunks(String.to_charlist(path), [:abstract_code]) do
      {:ok, {^module, [abstract_code: {:raw_abstract_v1, forms}]}} ->
        functions =
          for {:function, _, name, arity, clauses} <- forms,
              into: %{},
              do: {{name, arity}, clauses}

        imports =
          for {:attribute, _, :import, {remote, functions}} <- forms,
              function <- functions,
              into: %{},
              do: {function, remote}

        for {{name, arity}, clauses} <- functions do
          named = fn name, arity ->
            local = {name, arity}

            target =
              cond do
                is_map_key(functions, local) -> module
                is_map_key(imports, local) -> Map.fetch!(imports, local)
                :erl_internal.bif(name, arity) -> :erlang
                :erl_internal.guard_bif(name, arity) -> :erlang
                true -> :unresolved_local
              end

            {target, name, arity}
          end

          {{module, name, arity}, clauses |> collect(named, MapSet.new()) |> Enum.sort()}
        end

      {:ok, {^module, [abstract_code: :no_abstract_code]}} ->
        []

      error ->
        raise "reading abstract code for #{inspect(module)}: #{inspect(error)}"
    end
  end

  defp collect({:call, anno, {:remote, _, {:atom, _, mod}, {:atom, _, fun}}, args}, named, acc) do
    collect(args, named, MapSet.put(acc, {{mod, fun, length(args)}, line(anno)}))
  end

  defp collect({:call, anno, {:atom, _, fun}, args}, named, acc) do
    collect(args, named, MapSet.put(acc, {named.(fun, length(args)), line(anno)}))
  end

  defp collect({:call, anno, target, args}, named, acc) do
    callee =
      case target do
        {:remote, _, _, {:atom, _, fun}} -> {:dynamic_module, fun, length(args)}
        {:remote, _, {:atom, _, mod}, _} -> {:dynamic_function, mod, length(args)}
        {:remote, _, _, _} -> {:dynamic_module_function, :call, length(args)}
        _ -> {:dynamic_callback, :call, length(args)}
      end

    collect([target | args], named, MapSet.put(acc, {callee, line(anno)}))
  end

  defp collect(
         {:fun, anno, {:function, {:atom, _, mod}, {:atom, _, fun}, {:integer, _, arity}}},
         _,
         acc
       ),
       do: MapSet.put(acc, {{mod, fun, arity}, line(anno)})

  defp collect({:fun, anno, {:function, fun, arity}}, named, acc),
    do: MapSet.put(acc, {named.(fun, arity), line(anno)})

  defp collect({:fun, anno, {:function, _, _, _}}, _, acc),
    do: MapSet.put(acc, {{:dynamic_capture, :capture, 0}, line(anno)})

  defp collect({:op, anno, name, left, right}, named, acc) when name not in [:andalso, :orelse],
    do: collect([left, right], named, MapSet.put(acc, {{:erlang, name, 2}, line(anno)}))

  defp collect({:op, anno, name, operand}, named, acc),
    do: collect(operand, named, MapSet.put(acc, {{:erlang, name, 1}, line(anno)}))

  defp collect(ast, named, acc) when is_tuple(ast), do: collect(Tuple.to_list(ast), named, acc)

  defp collect(list, named, acc) when is_list(list),
    do: Enum.reduce(list, acc, &collect(&1, named, &2))

  defp collect(_, _, acc), do: acc

  defp line(anno), do: :erl_anno.line(anno)
end
