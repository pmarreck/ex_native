defmodule ExNative.Frontend.MapPaths do
  @moduledoc false
  alias ExNative.Frontend.Bindings

  def rewrite(functions) do
    Enum.map(functions, fn function ->
      implementation = function.implementation
      first_binding = fn ->
        max(Bindings.next_binding(implementation), Enum.max(Map.get(implementation, :params, []), fn -> -1 end) + 1)
      end
      {implementation, _next} = rewrite_term(implementation, first_binding)
      %{function | implementation: implementation}
    end)
  end

  defp rewrite_term(%{node: %{kind: "call", module: "Map", name: "update!"}} = expression, next) do
    with {root, _, _} <- update_parts(expression),
         {[_first, _second | _] = keys, leaf, inner_bindings} <- path(expression, [], []),
         true <- pure_leaf?(leaf),
         false <- references_any?(leaf, inner_bindings) do
      next = if is_function(next, 0), do: next.(), else: next
      replacement = fuse(expression, root, keys, leaf, next)
      {replacement, next + 2}
    else
      _ -> rewrite_children(expression, next)
    end
  end

  defp rewrite_term(value, next) when is_map(value), do: rewrite_children(value, next)
  defp rewrite_term(values, next) when is_list(values), do: Enum.map_reduce(values, next, &rewrite_term/2)
  defp rewrite_term(value, next), do: {value, next}

  defp rewrite_children(value, next) do
    {pairs, next} =
      Enum.map_reduce(Map.to_list(value), next, fn {key, value}, next ->
        {value, next} = rewrite_term(value, next)
        {{key, value}, next}
      end)

    {Map.new(pairs), next}
  end

  defp update_parts(%{node: %{kind: "call", module: "Map", name: "update!",
         args: [root, %{node: %{kind: "atom"}} = key, callback]}}),
    do: {root, key, callback}

  defp update_parts(_other), do: nil

  defp path(expression, keys, inner_bindings) do
    {_root, key, callback} = update_parts(expression)
    keys = [key | keys]

    case nested_call(callback) do
      {:ok, nested, binding} -> path(nested, keys, [binding | inner_bindings])
      :leaf -> {:lists.reverse(keys), callback, inner_bindings}
    end
  end

  defp nested_call(%{node: %{kind: "anonymous", clauses: [
         %{patterns: [%{node: %{kind: "variable", version: binding}}], guards: [], body: body}
       ]}}) do
    case update_parts(body) do
      {%{node: %{kind: "variable", version: ^binding}}, _, _} -> {:ok, body, binding}
      _ -> :leaf
    end
  end

  defp nested_call(_other), do: :leaf

  defp pure_leaf?(%{node: %{kind: "function_ref", arity: 1}}), do: true
  defp pure_leaf?(%{node: %{kind: "anonymous", clauses: [%{patterns: [_]} | _]}}), do: true
  defp pure_leaf?(_other), do: false

  defp references_any?(%{kind: "variable", version: version}, bindings), do: version in bindings
  defp references_any?(value, bindings) when is_map(value), do: references_any?(Map.values(value), bindings)
  defp references_any?(values, bindings) when is_list(values), do: Enum.any?(values, &references_any?(&1, bindings))
  defp references_any?(_value, _bindings), do: false

  defp fuse(expression, root, keys, leaf, binding) do
    root_parameter = variable(expression, ".original_map", binding)
    leaf_parameter = variable(expression, ".original_callback", binding + 1)
    {_root, key, _callback} = update_parts(expression)
    fallback = %{expression | node: %{expression.node | args: [root_parameter, key, replace_leaf(expression, leaf_parameter)]}}
    patterns = Enum.map([root_parameter, leaf_parameter], &Map.take(&1, [:span, :node]))
    clause = %{patterns: patterns, guards: [], body: fallback}

    fallback = %{expression | id: expression.id <> ".fallback", node: %{kind: "anonymous", clauses: [clause]}}
    keys = %{expression | id: expression.id <> ".keys", node: %{kind: "tuple", items: keys}}
    %{expression | node: %{kind: "call", module: "exnative_bif", name: "map_update_path", args: [root, keys, leaf, fallback]}}
  end

  defp replace_leaf(expression, leaf) do
    {_root, _key, callback} = update_parts(expression)
    case nested_call(callback) do
      {:ok, nested, _binding} ->
        [clause] = callback.node.clauses
        {root, key, _callback} = update_parts(nested)
        nested = %{nested | node: %{nested.node | args: [root, key, replace_leaf(nested, leaf)]}}
        %{callback | node: %{callback.node | clauses: [%{clause | body: nested}]}}
      :leaf -> leaf
    end
  end

  defp variable(expression, suffix, version) do
    %{expression | id: expression.id <> suffix, node: %{kind: "variable", version: version}}
  end
end
