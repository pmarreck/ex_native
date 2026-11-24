defmodule ExNative.Frontend.EnumerableDelegates do
  def add(functions) do
    used = MapSet.new(functions, &{&1.module, &1.name, &1.arity})

    delegates =
      Enum.flat_map(functions, fn
        %{module: "Enumerable." <> _, name: "reduce", arity: 3, public: true} = function ->
          case project(function.implementation) do
            {implementation, domain} ->
              if MapSet.member?(used, {"Enumerable." <> String.capitalize(domain), "reduce", 3}) do
                []
              else
                name = available_name(function.module, used)

                [
                  %{
                    function
                    | name: name,
                      arity: 1,
                      public: false,
                      specs: [],
                      implementation: implementation
                  }
                  |> Map.merge(%{lifted: true, enumerable_source: domain})
                ]
              end

            nil ->
              []
          end

        _ ->
          []
      end)

    functions ++ delegates
  end

  defp available_name(module, used) do
    Stream.iterate(0, &(&1 + 1))
    |> Stream.map(&"__exnative_enumerable_source_#{&1}")
    |> Enum.find(&(not MapSet.member?(used, {module, &1, 1})))
  end

  defp project(%{kind: "direct", params: [source, state, callback], body: body} = implementation) do
    case projected_body(body, [state, callback]) do
      {body, domain} -> {%{implementation | params: [source], body: body}, domain}
      nil -> nil
    end
  end

  defp project(%{kind: "clauses", clauses: [clause]} = implementation) do
    case clause do
      %{
        patterns: [
          source,
          %{node: %{kind: "variable", version: state}},
          %{node: %{kind: "variable", version: callback}}
        ],
        guards: [],
        body: body
      }
      when is_integer(state) and is_integer(callback) and state != callback ->
        with false <- reads_control?(source, [state, callback]),
             {body, domain} <- projected_body(body, [state, callback]) do
          {%{implementation | clauses: [%{clause | patterns: [source], body: body}]}, domain}
        else
          _ -> nil
        end

      _ ->
        nil
    end
  end

  defp project(_implementation), do: nil

  defp projected_body(%{node: %{kind: "block", items: [_ | _] = items} = node} = body, control) do
    {last, prefix} = List.pop_at(items, -1)

    with false <- reads_control?(prefix, control),
         {source, domain} <- projected_body(last, control) do
      {%{body | node: %{node | items: prefix ++ [source]}}, domain}
    else
      _ -> nil
    end
  end

  defp projected_body(
         %{
           node: %{
             kind: "call",
             module: module,
             name: "reduce",
             args: [
               source,
               %{node: %{kind: "variable", version: state}},
               %{node: %{kind: "variable", version: callback}}
             ]
           }
         },
         [state, callback]
       )
       when module in ["Enumerable.List", "Enumerable.Range"] do
    unless reads_control?(source, [state, callback]) do
      domain = if module == "Enumerable.List", do: "list", else: "range"
      {source, domain}
    end
  end

  defp projected_body(_body, _control), do: nil

  defp reads_control?(%{node: %{version: version}}, control), do: version in control

  defp reads_control?(value, control) when is_map(value),
    do: Enum.any?(Map.values(value), &reads_control?(&1, control))

  defp reads_control?(value, control) when is_list(value),
    do: Enum.any?(value, &reads_control?(&1, control))

  defp reads_control?(_value, _control), do: false
end
