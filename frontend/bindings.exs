defmodule ExNative.Frontend.Bindings do
  def next_binding(term), do: last_binding(term, -1) + 1

  def normalize(implementation) do
    next = next_binding(implementation)

    case implementation do
      %{kind: "direct", params: params, body: body} ->
        next = Enum.reduce(params, next, fn version, next -> max(next, version + 1) end)
        {body, _next} = expression(body, next)
        %{implementation | body: body}

      %{kind: "clauses", clauses: clauses} ->
        {clauses, _next} = clauses(clauses, next)
        %{implementation | clauses: clauses}
    end
  end

  defp last_binding(%{version: version} = term, last) when is_integer(version),
    do: Enum.reduce(Map.values(term), max(version, last), &last_binding/2)

  defp last_binding(term, last) when is_map(term),
    do: Enum.reduce(Map.values(term), last, &last_binding/2)

  defp last_binding(term, last) when is_list(term), do: Enum.reduce(term, last, &last_binding/2)
  defp last_binding(_term, last), do: last

  defp expression(expr, next) do
    {prefix, value, next} = prepare(expr, next)

    ordered =
      case prefix do
        [] -> value
        _ -> %{expr | id: expr.id <> ".ordered", node: %{kind: "block", items: prefix ++ [value]}}
      end

    {ordered, next}
  end

  defp prepare(%{node: %{kind: "block", items: [_ | _] = items}}, next) do
    {last, previous} = List.pop_at(items, -1)

    {prefix, next} =
      Enum.map_reduce(previous, next, fn item, next ->
        {prefix, value, next} = prepare(item, next)
        {prefix ++ [value], next}
      end)

    {before_last, value, next} = prepare(last, next)
    {Enum.concat(prefix) ++ before_last, value, next}
  end

  defp prepare(%{node: %{kind: "assignment", value: rhs} = node} = expr, next) do
    {prefix, rhs, next} = operand(rhs, next)
    {prefix, %{expr | node: %{node | value: rhs}}, next}
  end

  defp prepare(%{node: %{kind: "case", subject: subject, clauses: clauses} = node} = expr, next) do
    {prefix, subject, next} = operand(subject, next)
    {clauses, next} = clauses(clauses, next)
    {prefix, %{expr | node: %{node | subject: subject, clauses: clauses}}, next}
  end

  defp prepare(%{node: %{kind: "receive", clauses: entries, timeout: timeout} = node} = expr, next) do
    {entries, next} = clauses(entries, next)
    {prefix, timeout, next} =
      case timeout do
        nil ->
          {[], nil, next}

        [duration, body] ->
          {prefix, duration, next} = operand(duration, next)
          {body, next} = expression(body, next)
          {prefix, [duration, body], next}
      end
    {prefix, %{expr | node: %{node | clauses: entries, timeout: timeout}}, next}
  end

  defp prepare(%{node: %{kind: "cond", entries: entries}} = expr, next) do
    {entries, next} =
      Enum.map_reduce(entries, next, fn [condition, body], next ->
        span = condition.span
        {prefix, condition, next} = operand(condition, next)
        {body, next} = expression(body, next)
        {{prefix, %{condition | span: span}, body}, next}
      end)

    {[], scoped_cond(expr, entries), next}
  end

  defp prepare(%{node: %{kind: "with"} = node} = expr, next) do
    {steps, next} = Enum.map_reduce(node.steps, next, &with_step/2)
    {success, next} = expression(node.success, next)

    {otherwise, next} =
      case node.otherwise do
        nil -> {nil, next}
        alternatives -> clauses(alternatives, next)
      end

    node = %{node | steps: Enum.concat(steps), success: success, otherwise: otherwise}
    {[], %{expr | node: node}, next}
  end

  defp prepare(%{node: %{kind: "for"} = node} = expr, next) do
    {steps, next} = Enum.map_reduce(node.steps, next, &for_step/2)
    {result, next} = for_result(node.result, next)
    {[], %{expr | node: %{node | steps: Enum.concat(steps), result: result}}, next}
  end

  defp prepare(%{node: %{kind: "try"} = node} = expr, next) do
    {body, next} = expression(node.body, next)
    {success, next} = if node.success, do: clauses(node.success, next), else: {nil, next}
    {rescues, next} = clauses(node.rescues, next)
    {catches, next} = clauses(node.catches, next)
    {exits, next} = clauses(node.exits, next)
    {errors, next} = clauses(node.errors, next)
    {cleanup, next} = if node.cleanup, do: expression(node.cleanup, next), else: {nil, next}
    node = %{node | body: body, success: success, cleanup: cleanup, rescues: rescues, catches: catches, exits: exits, errors: errors}
    {[], %{expr | node: node}, next}
  end

  defp prepare(%{node: %{kind: "call", args: args} = node} = expr, next) do
    {prefix, args, next} = operands(args, next)
    {prefix, %{expr | node: %{node | args: args}}, next}
  end

  defp prepare(%{node: %{kind: "invoke", callee: callee, args: args} = node} = expr, next) do
    {prefix, [callee | args], next} = operands([callee | args], next)
    {prefix, %{expr | node: %{node | callee: callee, args: args}}, next}
  end

  defp prepare(%{node: %{kind: "tuple", items: items} = node} = expr, next) do
    {prefix, items, next} = operands(items, next)
    {prefix, %{expr | node: %{node | items: items}}, next}
  end

  defp prepare(%{node: %{kind: "bit_build", segments: segments} = node} = expr, next) do
    fields = Enum.map(segments, &{&1, bit_operand_paths(&1)})
    values = for {segment, paths} <- fields, path <- paths, do: get_in(segment, path)
    {prefix, values, next} = operands(values, next)

    {segments, []} =
      Enum.map_reduce(fields, values, fn {segment, paths}, values ->
        Enum.reduce(paths, {segment, values}, fn path, {segment, [value | remaining]} ->
          {put_in(segment, path, value), remaining}
        end)
      end)

    {prefix, %{expr | node: %{node | segments: segments}}, next}
  end

  defp prepare(%{node: %{kind: "list", items: items, tail: nil} = node} = expr, next) do
    {prefix, items, next} = operands(items, next)
    {prefix, %{expr | node: %{node | items: items}}, next}
  end

  defp prepare(%{node: %{kind: "list", items: items, tail: tail} = node} = expr, next) do
    {prefix, items, next} = operands(items ++ [tail], next)
    {tail, items} = List.pop_at(items, -1)
    {prefix, %{expr | node: %{node | items: items, tail: tail}}, next}
  end

  defp prepare(%{node: %{kind: "map", entries: entries} = node} = expr, next) do
    {prefix, items, next} = operands(Enum.concat(entries), next)
    {prefix, %{expr | node: %{node | entries: Enum.chunk_every(items, 2)}}, next}
  end

  defp prepare(%{node: %{kind: "map_update", map: map, key: key, value: value} = node} = expr, next) do
    {prefix, [map, key, value], next} = operands([map, key, value], next)
    {prefix, %{expr | node: %{node | map: map, key: key, value: value}}, next}
  end

  defp prepare(%{node: %{kind: "map_update_batch", map: map, entries: entries} = node} = expr, next) do
    {prefix, [map | fields], next} = operands([map | Enum.concat(entries)], next)
    {prefix, %{expr | node: %{node | map: map, entries: Enum.chunk_every(fields, 2)}}, next}
  end

  defp prepare(%{node: %{kind: "struct", fields: fields} = node} = expr, next) do
    {names, values} = Enum.map(fields, &List.to_tuple/1) |> Enum.unzip()
    {prefix, values, next} = operands(values, next)
    fields = Enum.zip_with(names, values, fn name, value -> [name, value] end)
    {prefix, %{expr | node: %{node | fields: fields}}, next}
  end

  defp prepare(%{node: %{kind: "field", receiver: receiver} = node} = expr, next) do
    {prefix, receiver, next} = operand(receiver, next)
    {prefix, %{expr | node: %{node | receiver: receiver}}, next}
  end

  defp prepare(%{node: %{kind: "raise", message: message} = node} = expr, next) do
    {prefix, message, next} = operand(message, next)
    {prefix, %{expr | node: %{node | message: message}}, next}
  end

  defp prepare(%{node: %{kind: "atom_words", value: value} = node} = expr, next) do
    {prefix, value, next} = operand(value, next)
    {prefix, %{expr | node: %{node | value: value}}, next}
  end

  defp prepare(expr, next), do: {[], expr, next}

  defp bit_operand_paths(%{value: _, size: %{kind: "variable"}}),
    do: [[:value], [:size, :value]]

  defp bit_operand_paths(%{value: _, size: %{node: _}}), do: [[:value], [:size]]
  defp bit_operand_paths(%{value: _}), do: [[:value]]
  defp bit_operand_paths(%{kind: "unsupported"}), do: []

  defp scoped_cond(origin, clauses) do
    {plain, scoped} = Enum.split_while(clauses, fn {prefix, _, _} -> prefix == [] end)
    entries = Enum.map(plain, fn {[], condition, body} -> [condition, body] end)

    case scoped do
      [] ->
        %{origin | node: %{kind: "cond", entries: entries}}

      [{prefix, condition, body} | rest] ->
        # A condition's assignments remain in scope for its successful body.
        # Earlier clauses still short-circuit before these assignments run.
        always = %{condition | id: condition.id <> ".always", node: %{kind: "atom", value: "true"}}
        fallback = %{condition | id: condition.id <> ".fallback"}

        inner =
          case rest do
            [] -> [[condition, body]]
            _ -> [[condition, body], [always, scoped_cond(fallback, rest)]]
          end

        branch = %{condition | id: condition.id <> ".branch", node: %{kind: "cond", entries: inner}}
        block = %{condition | id: condition.id <> ".scope", node: %{kind: "block", items: prefix ++ [branch]}}

        case entries do
          [] -> block
          _ -> %{origin | node: %{kind: "cond", entries: entries ++ [[%{always | id: condition.id <> ".enter"}, block]]}}
        end
    end
  end

  defp clauses(clauses, next) do
    Enum.map_reduce(clauses, next, fn clause, next ->
      {body, next} = expression(clause.body, next)
      {%{clause | body: body}, next}
    end)
  end

  defp with_step(%{kind: "effect", value: value}, next) do
    {prefix, value, next} = prepare(value, next)
    {Enum.map(prefix ++ [value], &with_effect/1), next}
  end

  defp with_step(%{kind: "generator", value: value} = step, next) do
    {value, next} = expression(value, next)
    {[%{step | value: value}], next}
  end

  defp with_step(step, next) do
    {prefix, value, next} = operand(step.value, next)
    {Enum.map(prefix, &with_effect/1) ++ [%{step | value: value}], next}
  end

  defp with_effect(%{node: %{kind: "assignment"} = assignment, span: span}),
    do: Map.put(assignment, :span, span)

  defp with_effect(expr), do: %{kind: "effect", value: expr}

  defp for_step(%{kind: "filter", value: value} = step, next) do
    {prefix, condition, next} = prepare(value, next)
    effects = Enum.map(prefix, &%{kind: "filter", value: &1, check_truth: false})
    {effects ++ [%{step | value: condition}], next}
  end

  defp for_step(%{kind: "generator", value: value} = step, next) do
    {value, next} = expression(value, next)
    {[%{step | value: value}], next}
  end

  defp for_result(%{kind: "collect"} = result, next) do
    {into, next} = if result.into, do: expression(result.into, next), else: {nil, next}
    {body, next} = expression(result.body, next)
    {%{result | into: into, body: body}, next}
  end

  defp for_result(%{kind: "reduce"} = result, next) do
    {initial, next} = expression(result.initial, next)
    {clauses, next} = clauses(result.clauses, next)
    {%{result | initial: initial, clauses: clauses}, next}
  end

  defp operand(expr, next) do
    case prepare(expr, next) do
      {prefix, %{node: %{kind: "assignment", value: rhs} = node} = assignment, next} ->
        {saved, reference} = save(rhs, next)
        input = %{reference | id: assignment.id <> ".match-input"}
        matching = %{assignment | node: %{node | value: input}}
        {prefix ++ [saved, matching], reference, next + 1}

      prepared ->
        prepared
    end
  end

  defp operands(items, next) do
    {items, next} =
      Enum.map_reduce(items, next, fn item, next ->
        {prefix, item, next} = operand(item, next)
        {{prefix, item}, next}
      end)

    if Enum.any?(items, fn {prefix, _item} -> prefix != [] end) do
      # Save earlier effects before evaluating a later operand's assignments.
      # The expanded variable versions already encode each operand's visibility.
      {items, next} = Enum.map_reduce(items, next, &save_operand/2)
      {prefixes, references} = Enum.unzip(items)
      {Enum.concat(prefixes), references, next}
    else
      {[], Enum.map(items, &elem(&1, 1)), next}
    end
  end

  defp save_operand({prefix, %{node: %{kind: kind}} = item}, next)
       when kind in ["atom", "binary", "bitstring", "float", "integer", "variable"],
       do: {{prefix, item}, next}

  defp save_operand({prefix, item}, next) do
    {saved, reference} = save(item, next)
    {{prefix ++ [saved], reference}, next + 1}
  end

  defp save(value, version) do
    variable = %{kind: "variable", version: version}
    pattern = %{span: value.span, node: variable}

    saved = %{
      value
      | id: value.id <> ".save",
        node: %{kind: "assignment", pattern: pattern, value: value}
    }

    reference = %{value | id: value.id <> ".saved", node: variable}
    {saved, reference}
  end
end
