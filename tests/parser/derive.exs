# Writes parser test inputs drawn from Elixir's grammar, so that most of
# them parse and the parser's trees are compared, where most of the
# enumeration's inputs are rejected. It runs only in tests; nothing it
# produces ships.
#
#   elixir tests/parser/derive.exs GRAMMAR VOCABULARY OUT COUNT SEED [MAX_TOKENS]
#
# GRAMMAR is Elixir's elixir_parser.yrl, read as a specification: each input
# is a random derivation of its productions from the root symbol, of at
# most MAX_TOKENS terminals (default 24), leaving out the productions whose
# action reports an error. Each terminal is spelled with an entry of the
# full vocabulary in VOCABULARY (from `enumerate.exs vocabulary`) that
# Elixir's tokenizer reads as that terminal alone, except the terminals
# whose kind depends on what follows them (`f(`, `f[`, `a -1`, `&1`, `%{`,
# `.(`), which are spelled with the spacing that makes them. OUT is a
# bundle, as enumerate.exs writes one. The output depends only on the
# arguments.
defmodule Derive do
  # Terminals spelled by their context rather than by a vocabulary entry,
  # and delimiters, which Elixir's tokenizer rejects alone.
  @spelled %{
    "(": ["("],
    ")": [")"],
    "[": ["["],
    "]": ["]"],
    "{": ["{"],
    "}": ["}"],
    "<<": ["<<"],
    ">>": [">>"],
    do: ["do"],
    end: ["end"],
    fn: ["fn"],
    paren_identifier: ["f"],
    bracket_identifier: ["f"],
    do_identifier: ["f"],
    op_identifier: ["f"],
    capture_int: ["&"],
    dot_call_op: ["."],
    "%{}": ["%"],
    "%": ["%"],
    eol: ["\n"]
  }

  # Terminals written with no space after them: the kind of the left one
  # depends on it (`f(`, `f[`, `&1`, `%{`), or a space is not allowed.
  @glue_right [:paren_identifier, :bracket_identifier, :capture_int, :dot_call_op, :"%{}", :%, :., :at_op]

  def main([grammar, vocabulary, out, count, seed | rest]) do
    max =
      case rest do
        [max] -> String.to_integer(max)
        [] -> 24
      end

    spellings = spellings(:erlang.binary_to_term(File.read!(vocabulary)) |> Map.fetch!("full"))
    all = rules(File.read!(grammar))
    missing = for {_, rhs} <- all, rhs <- rhs, {:t, t} <- rhs, not Map.has_key?(spellings, t), uniq: true, do: t
    # A production with a terminal that has no spelling is never derived;
    # a nonterminal left without productions has no finite length.
    unspellable = MapSet.new(missing, &{:t, &1})

    rules =
      all
      |> Map.new(fn {left, rights} ->
        {left, Enum.reject(rights, &Enum.any?(&1, fn symbol -> MapSet.member?(unspellable, symbol) end))}
      end)
      |> Map.reject(fn {_, rights} -> rights == [] end)
      # Every input holds an expression: no empty programs.
      |> Map.update!(:grammar, fn rights -> Enum.filter(rights, &({:n, :expr_list} in &1)) end)
    lengths = min_lengths(rules)
    distances = distances(rules)
    :rand.seed(:exsss, {String.to_integer(seed), max, 29})

    # Production uses across all inputs so far, so that rare productions
    # catch up, and each input's focus: the nonterminal used least so far,
    # which the derivation steers toward, so that deep forms (containers,
    # anonymous functions, clauses) are reached as often as shallow ones.
    context = {rules, lengths, distances}

    {texts, _} =
      Enum.map_reduce(1..String.to_integer(count)//1, %{}, fn _, global ->
        target = 2 + :rand.uniform(max - 2)
        # Choosing a focus counts as a use, so that one the derivation cannot
        # reach does not stay the least used and take every turn. The keys
        # are sorted first: a map's key order follows the atom table, which
        # can differ between runs, and the output must not.
        nonterminals = rules |> Map.keys() |> Enum.sort()
        focus = Enum.min_by(Enum.shuffle(nonterminals), &Map.get(global, {:focus, &1}, 0))
        global = Map.update(global, {:focus, focus}, 1, &(&1 + 1))
        {terminals, {_, global, _}} = expand({:n, :grammar}, target, context, {%{}, global, focus})
        {render(terminals, spellings), global}
      end)

    write_bundle(out, texts)
    IO.puts(:stderr, "terminals without a spelling, never derived: #{inspect(Enum.sort(missing))}")
  end

  # The productions before `Erlang code.`, by left side: each a list of
  # {:t, terminal} and {:n, nonterminal}, without those whose action calls an
  # error function.
  defp rules(text) do
    [rules_text | _] = String.split(text, "\nErlang code.")

    # Each production starts a line, `left -> right : action`, its action
    # running on until a blank line or the next production.
    productions =
      rules_text
      |> String.split("\n")
      |> Enum.chunk_while(
        nil,
        fn line, current ->
          cond do
            line =~ ~r/^[a-z_]+ +-> / -> if current, do: {:cont, current, [line]}, else: {:cont, [line]}
            current && String.trim(line) != "" -> {:cont, current ++ [line]}
            current -> {:cont, current, nil}
            true -> {:cont, nil}
          end
        end,
        fn
          nil -> {:cont, nil}
          current -> {:cont, current, nil}
        end
      )
      |> Enum.map(fn [first | more] ->
        [_, left, right, action] = Regex.run(~r/^([a-z_]+) +-> (.*?) +:(.*)$/, first)
        [left, right, Enum.join([action | more], "\n")]
      end)
      |> Enum.reject(fn [_, _, action] -> action =~ ~r/\berror_[a-z_]+\(|return_error/ end)

    lefts = MapSet.new(productions, fn [left | _] -> left end)

    productions
    |> Enum.map(fn [left, right, _] ->
      symbols =
        right
        |> String.split()
        |> Enum.reject(&(&1 == "'$empty'"))
        |> Enum.map(fn symbol ->
          name = symbol |> String.trim("'")
          if MapSet.member?(lefts, symbol), do: {:n, String.to_atom(name)}, else: {:t, String.to_atom(name)}
        end)

      {String.to_atom(left), symbols}
    end)
    |> Enum.group_by(&elem(&1, 0), &elem(&1, 1))
  end

  # The fewest terminals each nonterminal derives, by fixpoint.
  defp min_lengths(rules) do
    Stream.iterate(%{}, fn known ->
      Map.new(rules, fn {left, rights} ->
        best = rights |> Enum.map(&length_of(&1, known)) |> Enum.min()
        {left, best}
      end)
    end)
    |> Stream.chunk_every(2, 1)
    |> Enum.find(fn [a, b] -> a == b end)
    |> hd()
  end

  defp length_of(symbols, known) do
    Enum.reduce(symbols, 0, fn
      {:t, _}, sum -> sum + 1
      {:n, n}, sum -> sum + Map.get(known, n, 1_000_000)
    end)
  end

  # A derivation of `symbol` in at most `budget` terminals, as a list of
  # terminals, and the uses of each production in this derivation and in
  # all so far: a production among those that fit, weighted inversely to
  # its uses so far and halved for each use in this derivation, so that
  # choices spread over the grammar; each symbol is given what the others
  # leave.
  defp expand({:t, t}, _budget, _context, state), do: {[t], state}

  defp expand({:n, n}, budget, {rules, lengths, distances} = context, {local, global, focus}) do
    # Reaching the focus ends the steering.
    focus = if focus == n, do: nil, else: focus
    fitting = rules |> Map.get(n, []) |> Enum.filter(&(length_of(&1, lengths) <= budget))
    toward = toward(fitting, n, focus, distances)
    choices = if toward == [], do: fitting, else: toward

    production =
      weighted(choices, fn p ->
        1 / (1 + Map.get(global, {n, p}, 0)) / :math.pow(2, Map.get(local, {n, p}, 0))
      end)

    global = global |> Map.update({n, production}, 1, &(&1 + 1)) |> Map.update(n, 1, &(&1 + 1))
    state = {Map.update(local, {n, production}, 1, &(&1 + 1)), global, focus}
    minimum = length_of(production, lengths)

    {terminals, _, state} =
      Enum.reduce(production, {[], budget - minimum, state}, fn symbol, {acc, spare, state} ->
        own = length_of([symbol], lengths)
        {derived, state} = expand(symbol, own + spare, context, state)
        {[derived | acc], spare - (length(derived) - own), state}
      end)

    {terminals |> Enum.reverse() |> Enum.concat(), state}
  end

  # The productions that bring the focus closer.
  defp toward(_productions, _n, nil, _distances), do: []

  defp toward(productions, n, focus, distances) do
    here = Map.get(distances, {n, focus})

    Enum.filter(productions, fn production ->
      here != nil and
        Enum.any?(production, fn
          {:n, m} -> m == focus or Map.get(distances, {m, focus}, here) < here
          _ -> false
        end)
    end)
  end

  # The fewest expansions from each nonterminal to each it can reach.
  defp distances(rules) do
    edges = Map.new(rules, fn {n, rights} -> {n, for(p <- rights, {:n, m} <- p, uniq: true, do: m)} end)

    for {start, _} <- rules, reduce: %{} do
      acc -> bfs([{start, 0}], MapSet.new([start]), edges, start, acc)
    end
  end

  defp bfs([], _seen, _edges, _start, acc), do: acc

  defp bfs([{n, d} | queue], seen, edges, start, acc) do
    next = Enum.reject(Map.get(edges, n, []), &MapSet.member?(seen, &1))
    acc = Enum.reduce(next, acc, &Map.put(&2, {start, &1}, d + 1))
    bfs(queue ++ Enum.map(next, &{&1, d + 1}), Enum.into(next, seen), edges, start, acc)
  end

  defp weighted(choices, weight) do
    weights = Enum.map(choices, weight)
    pick = :rand.uniform() * Enum.sum(weights)

    choices
    |> Enum.zip(weights)
    |> Enum.reduce_while(pick, fn {choice, w}, left -> if left <= w, do: {:halt, choice}, else: {:cont, left - w} end)
    |> case do
      left when is_float(left) -> List.last(choices)
      choice -> choice
    end
  end

  # Spellings by terminal: each full-vocabulary entry that Elixir's tokenizer
  # reads as one token, under that token's kind, and the contextual ones.
  defp spellings(vocabulary) do
    read =
      for text <- vocabulary, [token] <- [tokens(text)], reduce: %{} do
        acc -> Map.update(acc, elem(token, 0), [text], &(&1 ++ [text]))
      end

    Map.merge(read, @spelled)
  end

  defp tokens(text) do
    case :elixir_tokenizer.tokenize(String.to_charlist(text), 1, 1, []) do
      {:ok, _, _, _, tokens, _} -> tokens |> Enum.reverse() |> Enum.reject(&(elem(&1, 0) == :eol))
      _ -> []
    end
  end

  # The text of a list of terminals, with the spacing their kinds need.
  defp render(terminals, spellings) do
    # Elixir's tokenizer reads `%{` as the map's two tokens at once, so the
    # grammar's newline between them is never written.
    terminals = drop_eol_after_map(terminals)

    terminals
    |> Enum.map(&{&1, Enum.random(Map.fetch!(spellings, &1))})
    |> Enum.chunk_every(2, 1)
    |> Enum.with_index()
    |> Enum.map(fn
      {[{left, text}, {right, _}], index} ->
        before = if index > 0, do: Enum.at(terminals, index - 1)
        text <> gap(left, right, before)

      {[{_, text}], _} -> text
    end)
    |> Enum.join()
  end

  defp drop_eol_after_map([:"%{}", :eol | rest]), do: drop_eol_after_map([:"%{}" | rest])
  defp drop_eol_after_map([t | rest]), do: [t | drop_eol_after_map(rest)]
  defp drop_eol_after_map([]), do: []

  # `a: ` needs whitespace after it, even before a newline.
  defp gap(:kw_identifier, _right, _before), do: " "
  defp gap(:eol, _right, _before), do: ""
  defp gap(_left, :eol, _before), do: ""
  # `%(` and `%[` are tokenizer errors; `% (a) {}` is a struct.
  defp gap(:%, right, _before) when right in [:"(", :"["], do: " "
  # `a -1`: the operator after an op_identifier holds on to its operand.
  defp gap(:dual_op, _right, :op_identifier), do: ""
  defp gap(left, right, _before) when left in @glue_right or right in [:., :dot_call_op], do: ""
  defp gap(_left, _right, _before), do: " "

  defp write_bundle(out, texts) do
    File.open!(out, [:write, :binary, :raw, :delayed_write], fn device ->
      texts
      |> Stream.with_index()
      |> Enum.each(fn {text, index} ->
        path = "#{div(index, 4000)}/#{index}.exs"
        content = text <> "\n"
        :ok = :file.write(device, [<<byte_size(path)::32>>, path, <<byte_size(content)::32>>, content])
      end)
    end)
  end
end

Derive.main(System.argv())
