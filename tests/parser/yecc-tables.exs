# Writes the tables of the parser that pinned OTP's yecc generates for a
# grammar, in the comparable form of crates/exnative-lalr/src/dump.rs, for
# the check that compares ExNative's LALR(1) generator with yecc. It runs
# yecc unmodified and reads the generated module with Erlang's own parser,
# so the tables are yecc's as its parser executes them: for each state, the
# action of the first clause matching each terminal, the action of its
# clause for any terminal (a default reduction, or an error), and its gotos.
# A reduction is named by its head, its length and its rule's action line,
# which the `-file` directive before each action function gives: yecc
# writes the action's line less 4, and Erlang numbers the line after the
# directive, the function's, one more; `id` names one with no action
# function, which
# yecc writes for an action that only returns the first symbol. It runs
# only in tests; nothing it produces ships.
#
#   elixir yecc-tables.exs GRAMMAR OUT

defmodule YeccTables do
  def main([grammar, out]) do
    erl = out <> ".erl"

    case :yecc.file(String.to_charlist(grammar), parserfile: String.to_charlist(erl)) do
      {:ok, _} -> :ok
      {:ok, _, _} -> :ok
      other -> raise "yecc failed: #{inspect(other)}"
    end

    {:ok, forms} = :epp.parse_file(String.to_charlist(erl), [])

    functions =
      for {:function, anno, name, _arity, clauses} <- forms, into: %{} do
        {name, {:erl_anno.line(anno), clauses}}
      end

    gotos = gotos(functions)
    code = state_functions(functions, gotos)
    states = code |> Map.keys() |> Enum.sort()

    text =
      for state <- states do
        {actions, default} = walk(functions, code[state], %{})

        [
          "state #{state}\n",
          for({t, act} <- Enum.sort(actions), do: "on #{Atom.to_string(t)} #{show(act)}\n"),
          "else #{show(default)}\n",
          for({head, to} <- Enum.sort(Map.get(gotos, state, %{})), do: "goto #{head} #{to}\n")
        ]
      end

    File.write!(out, text)
    IO.puts("#{length(states)} states")
  end

  # %{from => %{head => to}} from the yeccgoto_HEAD functions.
  defp gotos(functions) do
    for {name, {_, clauses}} <- functions,
        head = strip(name, "yeccgoto_"),
        head != nil,
        {:clause, _, [from | _], _, [{:call, _, {:atom, _, fun}, [to | _]}]} <- clauses,
        reduce: %{} do
      acc ->
        from = state_number(from)
        to = target(to, fun)
        Map.update(acc, from, %{head => to}, &Map.put(&1, head, to))
    end
  end

  # The function holding each state's code: the dispatcher's choice, the
  # state's own function, or the representative a goto jumps to.
  defp state_functions(functions, gotos) do
    {_, dispatcher} = functions[:yeccpars2]

    dispatched =
      for {:clause, _, [n | _], _, [{:call, _, {:atom, _, fun}, _}]} <- dispatcher,
          match?({:match, _, {:integer, _, _}, _}, n),
          into: %{},
          do: {state_number(n), fun}

    own =
      for {name, _} <- functions,
          number = strip(name, "yeccpars2_"),
          number != nil and match?({_, ""}, Integer.parse(number)),
          into: %{},
          do: {String.to_integer(number), name}

    targets =
      for {_, {_, clauses}} <- functions,
          {:clause, _, _, _, body} <- clauses,
          {:call, _, {:atom, _, fun}, [to | _]} <- [List.last(body)],
          strip(fun, "yeccpars2_") != nil,
          match?({:integer, _, _}, to),
          into: %{},
          do: {target(to, fun), fun}

    goto_targets = for {_, heads} <- gotos, {_, to} <- heads, into: MapSet.new(), do: to

    all = own |> Map.merge(targets) |> Map.merge(dispatched)
    missing = Enum.reject(goto_targets, &Map.has_key?(all, &1))
    if missing != [], do: raise("no code found for states #{inspect(missing)}")
    all
  end

  defp walk(functions, fun, actions) do
    {_, clauses} = Map.fetch!(functions, fun)

    Enum.reduce_while(clauses, {actions, nil}, fn
      {:clause, _, [_, {:atom, _, t} | _], _, body}, {acc, nil} ->
        {:cont, {Map.put_new(acc, t, classify(body, functions)), nil}}

      {:clause, _, [_, {:var, _, _} | _], _, body}, {acc, nil} ->
        case classify(body, functions) do
          {:jump, next} -> {:halt, walk(functions, next, acc)}
          act -> {:halt, {acc, act}}
        end
    end)
  end

  defp classify(body, functions) do
    case body do
      [{:call, _, {:atom, _, :yeccpars1}, [_, {:integer, _, k} | _]}] ->
        {:shift, k}

      [{:tuple, _, [{:atom, _, :ok}, _]}] ->
        :accept

      [{:call, _, {:atom, _, :yeccerror}, _}] ->
        :error

      [{:call, _, {:atom, _, fun}, [{:var, _, :S}, {:var, _, :Cat}, {:var, _, :Ss} | _]}] ->
        {:jump, fun}

      _ ->
        reduction(body, functions)
    end
  end

  defp reduction(body, functions) do
    {length, body} =
      case body do
        [{:match, _, pattern, {:var, _, :Ss}} | rest] -> {conses(pattern) + 1, rest}
        _ -> {1, body}
      end

    {action, body} =
      case body do
        [{:match, _, {:var, _, :NewStack}, {:call, _, {:atom, _, fun}, _}} | rest] ->
          {line, _} = Map.fetch!(functions, fun)
          {Integer.to_string(line + 3), rest}

        _ ->
          {"id", body}
      end

    case body do
      [{:call, _, {:atom, _, fun}, [to, _, {:cons, _, _, {:var, _, :Ss}} | _]}] ->
        {:reduce0, action, target(to, fun)}

      [{:call, _, {:atom, _, goto}, _}] ->
        {:reduce, strip(goto, "yeccgoto_") || raise("not a goto: #{goto}"), length, action}
    end
  end

  defp conses({:cons, _, _, tail}), do: 1 + conses(tail)
  defp conses({:var, _, _}), do: 0

  defp state_number({:integer, _, n}), do: n
  defp state_number({:match, _, {:integer, _, n}, _}), do: n

  # A goto or a reduction's jump names its target state, or passes `_S`
  # to a reduce-only state's own function.
  defp target({:integer, _, n}, _fun), do: n
  defp target({:var, _, _}, fun), do: String.to_integer(strip(fun, "yeccpars2_"))

  defp strip(name, prefix) do
    case Atom.to_string(name) do
      ^prefix <> rest -> rest
      _ -> nil
    end
  end

  defp show({:shift, k}), do: "shift #{k}"
  defp show({:reduce, head, length, action}), do: "reduce #{head} #{length} #{action}"
  defp show({:reduce0, action, k}), do: "reduce0 #{action} #{k}"
  defp show(:accept), do: "accept"
  defp show(:error), do: "error"
end

YeccTables.main(System.argv())
