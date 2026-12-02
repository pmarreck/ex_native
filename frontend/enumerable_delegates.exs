defmodule ExNative.Frontend.EnumerableDelegates do
  def add(functions) do
    definitions = Map.new(functions, &{function_key(&1), &1})
    used = MapSet.new(Map.keys(definitions))
    roots = for function <- functions, root?(function), do: function_key(function)
    reached = reachable(roots, definitions, MapSet.new())

    {candidates, _used} =
      Enum.map_reduce(Enum.sort(reached), used, fn key, used ->
        function = Map.fetch!(definitions, key)
        name = available_name(function.module, used)
        {{key, function, name}, MapSet.put(used, {function.module, name, 1})}
      end)

    builtins =
      for {module, domain} <- [{"Enumerable.List", "list"}, {"Enumerable.Range", "range"}],
          key = {module, "reduce", 3},
          not MapSet.member?(used, key),
          into: %{},
          do: {key, {:builtin, domain}}

    protocol = {"Enumerable", "reduce", 3}
    # The projection applies to the built-in protocol and to our standard library.
    # A user definition can assign a different meaning to the same call.
    builtin_protocol? = Map.get(Map.get(definitions, protocol, %{adapter_fallback: true}), :adapter_fallback, false)

    builtins =
      if Map.has_key?(builtins, {"Enumerable.List", "reduce", 3}) and
           Map.has_key?(builtins, {"Enumerable.Range", "reduce", 3}) and builtin_protocol? do
        Map.put(builtins, protocol, {:builtin, "list_or_range"})
      else
        builtins
      end

    {targets, projected} = project_helpers(candidates, builtins, %{})

    companions = Map.new(projected, fn {_key, function} -> {function_key(function), function} end)

    reachable_companions =
      roots
      |> Enum.flat_map(fn key ->
        case Map.get(targets, key) do
          {name, _domain, _completion} -> [{elem(key, 0), name, 1}]
          _ -> []
        end
      end)
      |> reachable(companions, MapSet.new())

    source_reducers =
      for key <- roots, not Map.has_key?(targets, key) do
        function = Map.fetch!(definitions, key)
        name = available_name(function.module, used, "__exnative_enumerable_reduce", 3)
        source_reducer(function, name)
      end

    functions ++ (reachable_companions |> Enum.sort() |> Enum.map(&Map.fetch!(companions, &1))) ++ source_reducers
  end

  defp function_key(function), do: {function.module, function.name, function.arity}

  defp root?(%{module: "Enumerable." <> _, name: "reduce", arity: 3, public: true}), do: true
  defp root?(_function), do: false

  defp reachable([], _definitions, visited), do: visited

  defp reachable([key | pending], definitions, visited) do
    if MapSet.member?(visited, key) or not Map.has_key?(definitions, key) do
      reachable(pending, definitions, visited)
    else
      function = Map.fetch!(definitions, key)
      calls =
        function.implementation
        |> referenced_calls(elem(key, 2))
        |> Enum.map(fn {module, name, arity} -> {module || function.module, name, arity} end)

      reachable(calls ++ pending, definitions, MapSet.put(visited, key))
    end
  end

  defp referenced_calls(node, arity) when is_map(node) do
    case node do
      %{kind: "call", module: module, name: name, args: args} when length(args) == arity ->
        [{module, name, arity} | referenced_calls(args, arity)]

      _ ->
        node |> Map.values() |> referenced_calls(arity)
    end
  end

  defp referenced_calls(items, arity) when is_list(items), do: Enum.flat_map(items, &referenced_calls(&1, arity))
  defp referenced_calls(_node, _arity), do: []

  defp project_helpers(candidates, targets, projected) do
    {remaining, {targets, refined}} =
      Enum.map_reduce(candidates, {targets, projected}, fn {key, function, name} = candidate, {targets, found} ->
        case project(function.implementation, {function.module, targets}) do
          {implementation, domain, completion} ->
            companion = %{function | name: name, arity: 1, specs: [], implementation: implementation}
            companion = Map.put(companion, :lifted, true)

            companion =
              if root?(function) do
                companion
                |> Map.put(:enumerable_source, domain)
                |> Map.put(:enumerable_completion, completion)
              else
                Map.put(companion, :enumerable_origin, function.name)
              end

            {nil, {Map.put(targets, key, {name, domain, completion}), Map.put(found, key, companion)}}

          nil ->
            {candidate, {targets, found}}
        end
      end)

    if map_size(refined) == map_size(projected) do
      {targets, refined}
    else
      project_helpers(Enum.reject(remaining, &is_nil/1), targets, refined)
    end
  end

  defp available_name(module, used, prefix \\ "__exnative_enumerable_source", arity \\ 1) do
    Stream.iterate(0, &(&1 + 1))
    |> Stream.map(&"#{prefix}_#{&1}")
    |> Enum.find(&(not MapSet.member?(used, {module, &1, arity})))
  end

  defp source_reducer(function, name) do
    span = function.span
    id = "#{function.module}.#{name}/3"
    node = fn label, node -> %{id: id <> "." <> label, span: span, node: node} end
    variable = fn version -> %{kind: "variable", version: version} end
    argument = fn label, version -> node.(label, variable.(version)) end
    cont = fn label, value ->
      tag = node.(label <> ".tag", %{kind: "atom", value: "cont"})
      node.(label, %{kind: "tuple", items: [tag, value]})
    end

    next = node.("next", %{kind: "invoke", callee: argument.("step", 2),
      args: [argument.("item", 3), argument.("accumulator", 4)]})
    parameters = for version <- [3, 4], do: %{span: span, node: variable.(version)}
    step = callback(next, "continue", cont.("next_state", next), parameters)
    body = node.("reduce", %{kind: "call", module: nil, name: "reduce",
      args: [argument.("source", 0), cont.("initial_state", argument.("initial", 1)), step]})

    %{module: function.module, module_atom: function.module_atom, name: name, arity: 3,
      public: false, lifted: true, enumerable_reduce_wrapper: true, span: span,
      implementation: %{kind: "direct", params: [0, 1, 2], body: body}}
  end

  defp project(%{kind: "direct", params: [source, state, callback], body: body} = implementation, targets) do
    case projected_body(body, [state, callback], targets) do
      {body, domain, completion} -> {%{implementation | params: [source], body: body}, domain, completion}
      nil -> nil
    end
  end

  defp project(%{kind: "clauses", clauses: clauses} = implementation, targets) do
    case project_branches(clauses, &project_clause(&1, targets)) do
      {clauses, domain, completion} -> {%{implementation | clauses: clauses}, domain, completion}
      nil -> nil
    end
  end

  defp project(_implementation, _targets), do: nil

  defp project_clause(%{
         patterns: [
           source,
           %{node: %{kind: "variable", version: state}},
           %{node: %{kind: "variable", version: callback}}
         ],
         guards: guards,
         body: body
       } = clause, targets)
       when is_integer(state) and is_integer(callback) and state != callback do
    control = [state, callback]

    with false <- reads_control?([source | guards], control),
         {body, domain, completion} <- projected_body(body, control, targets) do
      {%{clause | patterns: [source], body: body}, domain, completion}
    else
      _ -> nil
    end
  end

  defp project_clause(_clause, _targets), do: nil

  defp project_branches(branches, project) do
    with [_ | _] = projected <- Enum.map(branches, project),
         true <- Enum.all?(projected, &match?({_, _, _}, &1)) do
      domain =
        case Enum.uniq_by(projected, &elem(&1, 1)) do
          [{_, one, _}] -> one
          _ -> "list_or_range"
        end

      case projected |> Enum.map(&elem(&1, 2)) |> Enum.reject(&is_nil/1) |> Enum.uniq() do
        [] -> {Enum.map(projected, &elem(&1, 0)), domain, nil}
        [completion] -> {Enum.map(projected, &with_completion(&1, completion)), domain, completion}
        completions ->
          if Enum.all?(completions, &(&1 in ["always", "success", "mixed"])) do
            {Enum.map(projected, &with_completion(&1, "mixed")), domain, "mixed"}
          end
      end
    else
      _ -> nil
    end
  end

  defp with_completion({%{body: body} = clause, _, policy}, completion),
    do: %{clause | body: apply_completion(body, policy, completion)}

  defp with_completion({[condition, body], _, policy}, completion),
    do: [condition, apply_completion(body, policy, completion)]

  defp apply_completion(body, nil, "mixed"),
    do: tag_completion(completion_pair(body, "success"), "success")

  defp apply_completion(body, policy, "mixed") when policy in ["always", "success"],
    do: tag_completion(body, policy)

  defp apply_completion(body, nil, policy), do: completion_pair(body, policy)
  defp apply_completion(body, _policy, _completion), do: body

  defp tag_completion(body, policy) do
    tag = %{body | id: body.id <> ".policy", node: %{kind: "atom", value: policy}}
    %{body | id: body.id <> ".tagged", node: %{kind: "tuple", items: [tag, body]}}
  end

  defp completion_pair(body, %{scoped: nested}) do
    completion_pair(completion_pair(body, nested), "always")
  end

  defp completion_pair(body, "transform") do
    variable = %{kind: "variable", version: ExNative.Frontend.Bindings.next_binding(body)}
    parameter = %{span: body.span, node: variable}
    result = %{body | id: body.id <> ".result", node: variable}
    finish = callback(body, "finish_identity", result, [parameter])
    %{body | id: body.id <> ".completion_pair", node: %{kind: "tuple", items: [body, finish]}}
  end

  defp completion_pair(body, completion) do
    empty = %{body | id: body.id <> ".noop", node: %{kind: "atom", value: "nil"}}
    parameters = if completion == "result", do: [%{span: body.span, node: %{kind: "wildcard"}}], else: []
    finish = callback(body, "finish_noop", empty, parameters)
    source =
      case completion do
        "always" -> callback(body, "acquire_noop", body)
        mode when mode in ["success", "result"] -> body
      end
    %{body | id: body.id <> ".completion_pair", node: %{kind: "tuple", items: [source, finish]}}
  end

  defp projected_body(%{node: %{kind: "block", items: [_ | _] = items} = node} = body, control, targets) do
    {last, prefix} = List.pop_at(items, -1)

    case projected_completion(last, prefix, control, targets) ||
           projected_transform(last, prefix, control, targets) do
      {items, domain, completion} ->
        {%{body | node: %{node | items: items}}, domain, completion}

      nil ->
        with false <- reads_control?(prefix, control),
             {source, domain, completion} <- projected_body(last, control, targets) do
          {%{body | node: %{node | items: prefix ++ [source]}}, domain, completion}
        else
          _ -> nil
        end
    end
  end

  defp projected_body(
         %{
           node: %{
             kind: "try", body: protected, cleanup: cleanup, success: nil,
             rescues: [], catches: [], exits: [], errors: []
           }
         } = body,
         control,
         targets
       ) when is_map(cleanup) do
    {protected, cleanup} = nested_cleanup(protected, cleanup)

    with false <- reads_control?(cleanup, control),
         {source, domain, inner} <- projected_body(protected, control, targets) do
      acquisition = callback(body, "acquire", source)
      completion = callback(body, "cleanup", cleanup)
      mode = if is_nil(inner), do: "always", else: %{scoped: inner}
      {%{body | node: %{kind: "tuple", items: [acquisition, completion]}}, domain, mode}
    else
      _ -> nil
    end
  end

  defp projected_body(%{node: %{kind: "case", subject: subject, clauses: clauses} = node} = body, control, targets) do
    with false <- reads_control?(subject, control),
         {clauses, domain, completion} <- project_branches(clauses, &project_case_clause(&1, control, targets)) do
      {%{body | node: %{node | clauses: clauses}}, domain, completion}
    else
      _ -> nil
    end
  end

  defp projected_body(%{node: %{kind: "cond", entries: entries} = node} = body, control, targets) do
    project = fn [condition, body] ->
      with false <- reads_control?(condition, control),
           {body, domain, completion} <- projected_body(body, control, targets) do
        {[condition, body], domain, completion}
      else
        _ -> nil
      end
    end

    case project_branches(entries, project) do
      {entries, domain, completion} -> {%{body | node: %{node | entries: entries}}, domain, completion}
      nil -> nil
    end
  end

  defp projected_body(
         %{
           node: %{
             kind: "call",
             module: module,
             name: name,
             args: [
               source,
               %{node: %{kind: "variable", version: state}},
               %{node: %{kind: "variable", version: callback}}
             ]
           } = call
         } = body,
         [state, callback],
         {owner, targets}
       ) do
    if not reads_control?(source, [state, callback]) do
      case Map.get(targets, {module || owner, name, 3}) do
        {:builtin, domain} ->
          checked = %{source | id: source.id <> ".delegate", node: %{kind: "enumerable_delegate", source: source, domain: domain}}
          {checked, domain, nil}
        {name, domain, completion} -> {%{body | node: %{call | name: name, args: [source]}}, domain, completion}
        nil -> nil
      end
    end
  end

  defp projected_body(_body, _control, _targets), do: nil

  # Directly nested try/after blocks enter both scopes before acquiring the
  # source. Running their cleanups under try/after preserves failure precedence.
  defp nested_cleanup(
         %{node: %{kind: "try", body: body, cleanup: inner, success: nil,
                   rescues: [], catches: [], exits: [], errors: []} = node} = protected,
         outer
       ) when is_map(inner) do
    finish = %{protected | id: protected.id <> ".nested_cleanup", node: %{node | body: inner, cleanup: outer}}
    nested_cleanup(body, finish)
  end

  defp nested_cleanup(protected, cleanup), do: {protected, cleanup}

  # A delegated result may pass through an assignment and independent effects.
  # Preserve the reduction as the result and run the effects after it succeeds.
  defp projected_completion(%{node: %{kind: "variable", version: result}} = last, items, control, targets) do
    {prefix, binding_and_effects} = Enum.split_while(items, fn item ->
      not match?(%{node: %{kind: "assignment", pattern: %{node: %{kind: "variable", version: ^result}}}}, item)
    end)

    with [%{node: %{pattern: binding, value: reduction}} | [_ | _] = effects] <- binding_and_effects,
         false <- reads_control?(prefix, control),
         false <- reads_control?(effects, control),
         {source, domain, nil} <- projected_body(reduction, control, targets) do
      body = %{last | id: last.id <> ".effects", node: %{kind: "block", items: effects}}
      observed? = reads_control?(effects, [result])
      parameters = if observed?, do: [binding], else: []
      completion = callback(last, "completion", body, parameters)
      pair = %{last | node: %{kind: "tuple", items: [source, completion]}}
      {prefix ++ [pair], domain, if(observed?, do: "result", else: "success")}
    else
      _ -> nil
    end
  end

  defp projected_completion(_last, _items, _control, _targets), do: nil

  # Forward the original controls once and defer the remaining block to the
  # consumer. Unlike an observing callback, the block returns the protocol result.
  defp projected_transform(last, items, control, targets) do
    Enum.find_value(Enum.with_index(items), fn
      {%{node: %{kind: "assignment", pattern: %{node: %{kind: "variable"}} = binding,
                 value: reduction}}, index} ->
        {prefix, [_binding | effects]} = Enum.split(items, index)
        suffix = effects ++ [last]

        with false <- reads_control?(prefix ++ suffix, control),
             {source, domain, nil} <- projected_body(reduction, control, targets) do
          body = %{last | id: last.id <> ".transform_body", node: %{kind: "block", items: suffix}}
          finish = callback(last, "transform", body, [binding])
          pair = %{last | node: %{kind: "tuple", items: [source, finish]}}
          {prefix ++ [pair], domain, "transform"}
        else
          _ -> nil
        end

      _ ->
        nil
    end)
  end

  defp callback(origin, label, body, parameters \\ []) do
    clause = %{patterns: parameters, guards: [], body: body}
    %{origin | id: origin.id <> "." <> label, node: %{kind: "anonymous", clauses: [clause]}}
  end

  defp project_case_clause(%{patterns: patterns, guards: guards, body: body} = clause, control, targets) do
    with false <- reads_control?(patterns ++ guards, control),
         {body, domain, completion} <- projected_body(body, control, targets) do
      {%{clause | body: body}, domain, completion}
    else
      _ -> nil
    end
  end

  defp reads_control?(%{node: %{version: version}}, control), do: version in control

  defp reads_control?(value, control) when is_map(value),
    do: Enum.any?(Map.values(value), &reads_control?(&1, control))

  defp reads_control?(value, control) when is_list(value),
    do: Enum.any?(value, &reads_control?(&1, control))

  defp reads_control?(_value, _control), do: false
end
