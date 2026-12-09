defmodule ExNative.Frontend.Closures do
  def lift(functions, replays) do
    used = MapSet.new(functions, &{&1.module, &1.name, &1.arity})
    source_reducers = Enum.any?(functions, &Map.get(&1, :enumerable_reduce_wrapper, false))
    initial = %{next: 0, next_for: 0, used: used, lifted: [], source_reducers: source_reducers, replays: replays}

    {functions, state} =
      Enum.map_reduce(functions, initial, fn function, state ->
        {origins, function} = Map.pop(function, :anonymous_origins, [])
        previous = state.lifted

        {implementation, state} =
          lower(function.implementation, {function.module, function.module_atom}, %{state | lifted: []})

        slots = returned_tuple_slots(implementation)
        tags = returned_case_tags(implementation)
        {for_reducers, lifted} = Enum.split_with(state.lifted, &Map.get(&1, :for_reducer, false))
        lifted = assign_origins(lifted, origins, function.implementation, slots, tags)
        {lifted, replays} = resolve_replayed_origins(lifted, origins, function.module_atom, state.replays)
        lifted = lifted ++ Enum.map(for_reducers, &Map.drop(&1, [:for_reducer, :origin_site]))
        lifted = if Map.get(function, :native_helper, false),
          do: Enum.map(lifted, &Map.put(&1, :native_helper, true)), else: lifted
        {%{function | implementation: implementation}, %{state | lifted: lifted ++ previous, replays: replays}}
      end)

    functions ++ Enum.reverse(state.lifted)
  end

  defp resolve_replayed_origins(lifted, origins, module, replays) do
    counts = Enum.frequencies_by(origins, & &1.arity)
    Enum.map_reduce(lifted, replays, fn function, replays ->
      {site, function} = Map.pop(function, :origin_site)
      with true <- is_integer(site) and not Map.has_key?(function, :stack_origin),
           true <- Map.get(counts, function.arity, 0) > 1,
           replay when not is_nil(replay) <- Map.get(replays, module) do
        {facts, replays} =
          if is_function(replay, 0) do
            facts = replay.()
            {facts, Map.put(replays, module, facts)}
          else
            {replay, replays}
          end

        case Map.get(facts, site) do
          %{arity: arity} = origin when arity == function.arity ->
            if Enum.any?(origins, &(Map.take(&1, [:name, :arity]) == origin)),
              do: {Map.put(function, :stack_origin, origin), replays}, else: {function, replays}
          _ -> {function, replays}
        end
      else
        _ -> {function, replays}
      end
    end)
  end

  defp assign_origins(lifted, origins, implementation, slots, tags) do
    parameters = parameter_indices(implementation)
    source_arities = Enum.frequencies_by(lifted, & &1.arity)
    source_locations = Enum.frequencies_by(lifted, &{&1.arity, location(&1)})
    source_raises = Enum.frequencies_by(lifted, &{&1.arity, location(&1), literal_raise(&1)})
    source_captures = Enum.frequencies_by(lifted, &{&1.arity, location(&1), captured_parameters(&1, parameters)})
    source_calls = Enum.frequencies_by(lifted, &{&1.arity, location(&1), nested_local_calls(&1)})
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
              _ ->
                choose_origin(function, location, positions, literal_raise(function), source_raises, :literal_raise) ||
                  choose_origin(function, location, positions, captured_parameters(function, parameters),
                                source_captures, :captured_parameters) ||
                  choose_origin(function, location, positions, nested_local_calls(function),
                                source_calls, :nested_local_calls) ||
                  returned_origin(positions, :returned_slot, slots[{function.name, arity}]) ||
                  returned_origin(positions, :returned_tag, tags[{function.name, arity}])
            end
        end

      if origin, do: Map.put(function, :stack_origin, Map.take(origin, [:name, :arity])), else: function
    end)
  end

  defp returned_tuple_slots(%{kind: "direct", body: body}) do
    closures = tuple_closures(body, %{})
    width = length(closures)

    if width > 1 and Enum.all?(closures, &is_tuple/1) and length(Enum.uniq(closures)) == width do
      Map.new(Enum.with_index(closures), fn {identity, index} -> {identity, {width, index}} end)
    else
      %{}
    end
  end

  defp returned_tuple_slots(_implementation), do: %{}

  defp returned_case_tags(%{
    kind: "direct", params: [version],
    body: %{node: %{kind: "case", subject: %{node: %{kind: "variable", version: version}}, clauses: clauses}}
  }) do
    entries =
      for %{patterns: [%{node: %{kind: "literal", value: %{node: literal}}}],
            guards: [], body: body} <- clauses,
          tag = returned_case_tag(literal),
          identity = closure_identity(body, %{}),
          do: {identity, tag}

    tags = Map.new(entries)

    if map_size(tags) == length(clauses) and
        length(Enum.uniq(Map.values(tags))) == length(clauses) do
      tags
    else
      %{}
    end
  end

  defp returned_case_tags(_implementation), do: %{}

  defp returned_case_tag(%{kind: "atom", value: value}), do: {:atom, value}
  defp returned_case_tag(%{kind: "integer", decimal: decimal}), do: {:integer, decimal}
  defp returned_case_tag(%{kind: "binary", hex: hex}), do: {:binary, hex}
  defp returned_case_tag(_literal), do: nil

  defp tuple_closures(%{node: %{kind: "tuple", items: items}}, bindings) do
    Enum.map(items, &closure_identity(&1, bindings))
  end

  # Resolve straight-line variable assignments to their lifted functions.
  # The matching BEAM proof independently identifies the actual return slots.
  defp tuple_closures(%{node: %{kind: "block", items: items}}, bindings) do
    with {assignments, [result]} <- Enum.split(items, -1),
         bindings when is_map(bindings) <- Enum.reduce_while(assignments, bindings, &closure_binding/2) do
      tuple_closures(result, bindings)
    else
      _ -> []
    end
  end

  defp tuple_closures(_expr, _bindings), do: []

  defp closure_binding(%{node: %{kind: "assignment", pattern: %{node: %{kind: "variable", version: version}}, value: value}}, bindings) do
    case closure_identity(value, bindings) do
      nil -> {:halt, :unknown}
      identity -> {:cont, Map.put(bindings, version, identity)}
    end
  end

  defp closure_binding(_expr, _bindings), do: {:halt, :unknown}

  defp closure_identity(%{node: %{kind: "closure", name: name, arity: arity, captures: captures}}, _bindings),
    do: {name, arity + length(captures)}

  defp closure_identity(%{node: %{kind: "variable", version: version}}, bindings), do: Map.get(bindings, version)
  defp closure_identity(_expr, _bindings), do: nil

  defp returned_origin(_origins, _fact, nil), do: nil
  defp returned_origin(origins, fact, evidence) do
    case Enum.filter(origins, &(Map.get(&1, fact) == evidence)) do
      [origin] -> origin
      _ -> nil
    end
  end

  defp choose_origin(function, location, positions, signature, source_facts, fact) do
    with false <- is_nil(signature),
         1 <- source_facts[{function.arity, location, signature}],
         [origin] <- Enum.filter(positions, &(Map.get(&1, fact) == signature)) do
      origin
    else
      _ -> nil
    end
  end

  defp parameter_indices(%{kind: "direct", params: versions}), do: Map.new(Enum.with_index(versions))
  defp parameter_indices(_implementation), do: %{}

  defp captured_parameters(%{implementation: %{captures: captures}}, parameters) do
    signature = Enum.map(captures, &Map.get(parameters, &1))
    if signature != [] and Enum.all?(signature, &is_integer/1), do: Enum.sort(signature), else: nil
  end

  defp literal_raise(%{implementation: %{clauses: [
    %{guards: [], body: %{node: %{kind: "raise", message: %{node: %{kind: "binary", hex: message}}}}}
  ]}}), do: message

  defp literal_raise(_function), do: nil

  defp nested_local_calls(%{arity: 0, implementation: %{clauses: [
    %{guards: [], body: %{node: %{kind: "call", module: nil, name: outer, args: [
      %{node: %{kind: "call", module: nil, name: inner, args: []}}
    ]}}}
  ]}}), do: {inner, outer}

  defp nested_local_calls(_function), do: nil

  defp location(function), do: {Path.expand(function.span.file), function.span.line}

  defp lower(%{node: %{kind: "for", list_result: list_result} = node} = expr, identity, state) do
    {node, state} = lower(Map.delete(node, :list_result), identity, state)

    case node do
      %{steps: [%{binary: false, guards: [], pattern: %{node: %{kind: "variable"}} = item}],
        result: %{kind: "collect", into: nil, unique: false, body: body}}
      when list_result and state.source_reducers ->
        version = ExNative.Frontend.Bindings.next_binding([item, body])
        variable = %{kind: "variable", version: version}
        parameter = %{span: expr.span, node: variable}
        tail = %{id: expr.id <> ".for.accumulator", span: expr.span, node: variable}
        next = %{expr | id: expr.id <> ".for.next", node: %{kind: "list", items: [body], tail: tail}}
        clause = %{patterns: [item, parameter], guards: [], body: next}
        reducer = %{expr | id: expr.id <> ".for.reducer", node: %{kind: "anonymous", clauses: [clause]}}
        {reducer, state} = lift_anonymous(reducer, identity, state, :for_reducer)
        {%{expr | node: Map.put(node, :source_reducer, reducer)}, state}

      _ ->
        {%{expr | node: node}, state}
    end
  end

  defp lower(%{node: %{kind: "anonymous"}} = expr, identity, state) do
    lift_anonymous(expr, identity, state, :source)
  end

  # A map's entries are visited in key order, which fixes the order in which
  # lifted functions are named. :lists.sort/1 sorts the entry list itself;
  # Enum.sort/1 on the map would merge-sort it as a generic enumerable.
  defp lower(term, module, state) when is_map(term) do
    {entries, state} =
      term
      |> :maps.to_list()
      |> :lists.sort()
      |> Enum.map_reduce(state, fn {key, value}, state ->
        {value, state} = lower(value, module, state)
        {{key, value}, state}
      end)

    {Map.new(entries), state}
  end

  defp lower(term, module, state) when is_list(term),
    do: Enum.map_reduce(term, state, &lower(&1, module, &2))

  defp lower(term, _module, state), do: {term, state}

  defp lift_anonymous(%{node: %{clauses: clauses}} = expr, {module, module_atom} = identity, state, kind) do
    environment = free_variables(clauses)
    arity = length(hd(clauses).patterns)
    total_arity = arity + length(environment)
    {prefix, counter} = if kind == :source, do: {"__exnative_fn", :next}, else: {"__exnative_for_step", :next_for}
    {name, state} = fresh_name(module, total_arity, state, prefix, counter)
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
    function =
      case {kind, Map.get(expr.node, :origin_site)} do
        {:for_reducer, _} -> Map.put(function, :for_reducer, true)
        {:source, site} when is_integer(site) -> Map.put(function, :origin_site, site)
        {:source, _} -> function
      end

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

  defp fresh_name(module, arity, state, prefix, counter) do
    index = Map.fetch!(state, counter)
    name = "#{prefix}_#{index}"
    key = {module, name, arity}
    state = Map.put(state, counter, index + 1)

    if MapSet.member?(state.used, key) do
      fresh_name(module, arity, state, prefix, counter)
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
