defmodule ExNative.Frontend.Closures do
  def lift(functions) do
    used = MapSet.new(functions, &{&1.module, &1.name, &1.arity})

    {functions, state} =
      Enum.map_reduce(functions, %{next: 0, used: used, lifted: []}, fn function, state ->
        {origins, function} = Map.pop(function, :anonymous_origins, [])
        previous = state.lifted

        {implementation, state} =
          lower(function.implementation, {function.module, function.module_atom}, %{state | lifted: []})

        lifted = assign_origins(state.lifted, origins)
        {%{function | implementation: implementation}, %{state | lifted: lifted ++ previous}}
      end)

    functions ++ Enum.reverse(state.lifted)
  end

  defp assign_origins(lifted, origins) do
    source_arities = Enum.frequencies_by(lifted, & &1.arity)
    beam_origins = Enum.group_by(origins, & &1.arity)

    Enum.map(lifted, fn function ->
      arity = function.arity

      # Only attach an identity when the compiled module and the source
      # lowering each contain a single occurrence at this captured arity.
      case {source_arities[arity], beam_origins[arity]} do
        {1, [origin]} -> Map.put(function, :stack_origin, origin)
        _ -> function
      end
    end)
  end

  defp lower(%{node: %{kind: "anonymous", clauses: clauses}} = expr, {module, module_atom} = identity, state) do
    environment = free_variables(clauses)
    arity = length(hd(clauses).patterns)
    total_arity = arity + length(environment)
    {name, state} = fresh_name(module, total_arity, state)
    {clauses, state} = lower(clauses, identity, state)

    function = %{
      module: module,
      module_atom: module_atom,
      name: name,
      arity: total_arity,
      public: false,
      lifted: true,
      span: expr.span,
      specs: [],
      implementation: %{kind: "clauses", captures: environment, clauses: clauses}
    }

    captures =
      Enum.map(environment, fn version ->
        %{
          id: "#{expr.id}.capture.#{version}",
          span: expr.span,
          node: %{kind: "variable", version: version}
        }
      end)

    node = %{kind: "closure", name: name, captures: captures, arity: arity}
    {%{expr | node: node}, %{state | lifted: [function | state.lifted]}}
  end

  defp lower(term, module, state) when is_map(term) do
    {entries, state} =
      term
      |> Enum.sort()
      |> Enum.map_reduce(state, fn {key, value}, state ->
        {value, state} = lower(value, module, state)
        {{key, value}, state}
      end)

    {Map.new(entries), state}
  end

  defp lower(term, module, state) when is_list(term),
    do: Enum.map_reduce(term, state, &lower(&1, module, &2))

  defp lower(term, _module, state), do: {term, state}

  defp fresh_name(module, arity, state) do
    name = "__exnative_fn_#{state.next}"
    key = {module, name, arity}
    state = %{state | next: state.next + 1}

    if MapSet.member?(state.used, key) do
      fresh_name(module, arity, state)
    else
      {name, %{state | used: MapSet.put(state.used, key)}}
    end
  end

  defp free_variables(clauses) do
    {defined, used} = variables(clauses, {MapSet.new(), MapSet.new()})
    used |> MapSet.difference(defined) |> Enum.sort()
  end

  defp variables(%{node: %{kind: "pin", version: version}}, {defined, used})
       when is_integer(version),
       do: {defined, MapSet.put(used, version)}

  defp variables(%{id: _, node: %{kind: "variable", version: version}}, {defined, used})
       when is_integer(version),
       do: {defined, MapSet.put(used, version)}

  defp variables(%{node: %{kind: "variable", version: version}}, {defined, used})
       when is_integer(version),
       do: {MapSet.put(defined, version), used}

  defp variables(term, bindings) when is_map(term),
    do: Enum.reduce(Map.values(term), bindings, &variables/2)

  defp variables(term, bindings) when is_list(term),
    do: Enum.reduce(term, bindings, &variables/2)

  defp variables(_term, bindings), do: bindings
end
