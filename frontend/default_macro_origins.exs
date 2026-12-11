defmodule ExNative.Frontend.DefaultMacroOrigins do
  @moduledoc false

  # Attributes the macro calls the compiler traced in file to the
  # definitions as written, given the default arguments its tree declares
  # (defaults/1), which is all of the tree this needs.
  def attribute(defaults, file, events) when is_map(defaults) do
    Enum.reduce(events, {%{}, []}, fn
      {{^file, module, {name, arity} = function, source, {line, column} = position}, count},
      {origins, ambiguous} ->
        declarations = Map.get(defaults, function, [])
        matches =
          for arguments <- declarations,
              {ordinal, positions} <- arguments,
              MapSet.member?(positions, position),
              do: {ordinal, length(arguments)}

        case matches do
          [{ordinal, length}] ->
            owners = for missing <- ordinal..length, do: {name, arity - missing}
            {record(origins, module, owners, source, count), ambiguous}

          [] ->
            if is_nil(column) and Enum.any?(List.flatten(declarations), fn {_ordinal, positions} ->
                 Enum.any?(positions, fn {default_line, _} -> default_line == line end)
               end) do
              {origins, [{module, function, source, position} | ambiguous]}
            else
              {record(origins, module, [function], source, count), ambiguous}
            end

          _overlapping ->
            {origins, [{module, function, source, position} | ambiguous]}
        end

      {other, _count}, {origins, ambiguous} ->
        {origins, [other | ambiguous]}
    end)
  end

  # The source positions of the default arguments of each definition in a
  # file's tree, by {name, arity}: only line and column, which the tree
  # parsed with columns alone gives as it does with token metadata.
  def defaults(quoted) do
    {_, definitions} =
      Macro.prewalk(quoted, %{}, fn
        {kind, _metadata, [form | _rest]} = declaration, definitions when kind in [:def, :defp] ->
          {declaration, function_defaults(form, definitions)}

        node, definitions ->
          {node, definitions}
      end)

    definitions
  end

  defp function_defaults({:when, _metadata, [head | _guards]}, definitions),
    do: function_defaults(head, definitions)

  defp function_defaults({name, _metadata, parameters}, definitions) when is_list(parameters) do
    positions =
      parameters
      |> Enum.flat_map(fn
        {:\\, _metadata, [_parameter, expr]} -> [source_positions(expr)]
        _parameter -> []
      end)
      |> Enum.reverse()
      |> Enum.with_index(1)
      |> Enum.map(fn {locations, ordinal} -> {ordinal, locations} end)

    if positions == [] do
      definitions
    else
      Map.update(definitions, {name, length(parameters)}, [positions], &[positions | &1])
    end
  end

  defp function_defaults(_form, definitions), do: definitions

  defp source_positions(expr) do
    {_, positions} = Macro.prewalk(expr, MapSet.new(), fn
      {_, metadata, _} = node, positions when is_list(metadata) ->
        {node, MapSet.put(positions, {metadata[:line], metadata[:column]})}

      node, positions ->
        {node, positions}
    end)
    positions
  end

  defp record(origins, module, owners, source, count) do
    Enum.reduce(owners, origins, fn owner, origins ->
      Map.update(origins, {module, owner}, %{source => count}, fn sources ->
        Map.update(sources, source, count, &(&1 + count))
      end)
    end)
  end
end
