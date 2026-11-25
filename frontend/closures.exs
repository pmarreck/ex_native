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
    source_locations = Enum.frequencies_by(lifted, &{&1.arity, location(&1)})
    source_raises = Enum.frequencies_by(lifted, &{&1.arity, location(&1), literal_raise(&1)})
    beam_origins = Enum.group_by(origins, & &1.arity)

    Enum.map(lifted, fn function ->
      arity = function.arity
      location = location(function)
      candidates = Map.get(beam_origins, arity, [])

      origin =
        case {source_arities[arity], candidates} do
          {1, [origin]} ->
            origin

          _ ->
            positions = Enum.filter(candidates, &(Map.get(&1, :location) == location))

            case {source_locations[{arity, location}], positions} do
              {1, [origin]} -> origin
              _ -> choose_literal_raise(function, location, positions, source_raises)
            end
        end

      if origin, do: Map.put(function, :stack_origin, Map.take(origin, [:name, :arity])), else: function
    end)
  end

  defp choose_literal_raise(function, location, positions, source_raises) do
    message = literal_raise(function)

    with true <- is_binary(message),
         1 <- source_raises[{function.arity, location, message}],
         [origin] <- Enum.filter(positions, &(Map.get(&1, :literal_raise) == message)) do
      origin
    else
      _ -> nil
    end
  end

  defp literal_raise(%{implementation: %{clauses: [
    %{guards: [], body: %{node: %{kind: "raise", message: %{node: %{kind: "binary", hex: message}}}}}
  ]}}), do: message

  defp literal_raise(_function), do: nil

  defp location(function), do: {Path.expand(function.span.file), function.span.line}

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
