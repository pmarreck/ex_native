# Writes the inputs of the parserEnumeration check, which compares
# ExNative's parser with pinned Elixir's on short inputs built from a
# vocabulary of tokens, where differences in precedence, adjacency and line
# rules show. It runs only in tests; nothing it produces ships.
#
#   elixir enumerate.exs vocabulary SRC OUT
#
# finds every operator Elixir's tokenizer (in SRC, Elixir's lib/elixir/src)
# reads, by tokenizing every string of up to four ASCII punctuation
# characters, and every reserved word, by tokenizing every word of the
# tokenizer's and grammar's sources (and every pair of the reserved words,
# for `not in`). It adds them to the core vocabulary and to literal forms
# (sigils, heredocs, interpolation, quoted atoms and keys, number forms) as
# the full vocabulary, and writes both to OUT. It fails unless the inputs
# the check builds from the full vocabulary (`sequences` of one and two
# tokens with every joiner, `grid` and `spellings`) produce, as Elixir's
# tokenizer reads them, every terminal of Elixir's grammar
# (elixir_parser.yrl), every operator and every reserved word; and, as a
# control, unless the core vocabulary alone leaves some out.
#
#   elixir enumerate.exs sequences VOCABULARY NAME OUT LENGTH JOINER [COUNT SEED]
#
# writes each sequence of LENGTH tokens from the vocabulary NAME (core or
# full) in the file VOCABULARY, joined by JOINER (space, none or newline),
# one file each, in directories of 4,000; given COUNT and SEED, COUNT
# sequences drawn at random instead, where JOINER may be `mixed`, choosing
# a joiner at each gap.
#
#   elixir enumerate.exs grid VOCABULARY OUT
#
# writes every pair of operators as two binary operators (`a o1 b o2 c`, and
# with newlines after them), as a prefix beside a binary operator (spaced
# and attached), and as two prefixes, for precedence and associativity.
#
#   elixir enumerate.exs spellings VOCABULARY OUT
#
# writes every operator and reserved word as a name: captured, called after
# a `.`, as an atom, as a keyword key and called with parentheses.
#
# An OUT ending in `.bundle` is one file instead of a directory: for each
# input, a u32 length and the relative path it would have as a file
# (`0/0.exs`), then a u32 length and its text, lengths big-endian, which
# tests/parser/oracle.exs and parser-compare read as a corpus. The output
# depends only on the arguments.

defmodule Enumerate do
  # The core vocabulary, which the check enumerates to three tokens.
  @core ~w(a B :c 1 2.0 "s" 'q' ?x true nil @ &1 x: + - * / ++ <> == < && || ! not in |> <- \\\\ :: | => = ^ & .. ... // when -> ( \) [ ] { } %{ % << >> , ; . : do end fn)

  # Literal forms no operator or word search finds, one or more per kind of
  # token (`-1` after a name and a space makes the name an op_identifier).
  @forms ["false", "-1", "0x1F", "0b10", "0o7", "1_000", "1.0e3", "?\\n", "?\\s"] ++
           [":\"a b\"", ~S(:"a#{b}"), ~S(:'a#{1}'), ":a?", ":+", "a?", "b!", "_", "_x"] ++
           [~S("a#{b}"), ~S('a#{1}'), "\"\"\"\nh\n\"\"\"", "'''\nh\n'''", "~s(x)", "~r/a/i"] ++
           ["~w[a b]a", "~c'q'", "~S\"\"\"\nh\n\"\"\"", ~S[~s(a#{b})], ~S("k": ), ~S("k#{1}": )] ++
           [~S('k#{1}': ), "#c", "x.y", "x.()", "Foo.Bar", "__MODULE__", "unquote"] ++
           ["&Foo.b/1", "%{}", "{}", "[]", "<<>>", "x.(", "a(", "a["]

  # Terminals the oracle's tokenizer options cannot produce: the `_safe`
  # forms need `existing_atoms_only: true`, which Code.string_to_quoted/2
  # leaves off and the oracle does not set.
  @unreachable [:atom_safe, :kw_identifier_safe]

  @joiners %{"space" => " ", "none" => "", "newline" => "\n"}

  def main(["vocabulary", src, out]) do
    terminals = terminals(File.read!(Path.join(src, "elixir_parser.yrl")))
    operators = operators(terminals)
    words = words(src)
    full = Enum.uniq(@core ++ spellings_of(operators) ++ spellings_of(words) ++ @forms)
    names = Enum.uniq(spellings_of(operators) ++ spellings_of(words))
    binary = Enum.uniq(spellings_of(operators) ++ word_operators(words, terminals))
    vocabulary = %{"core" => @core, "full" => full, "operators" => binary, "names" => names}
    required = Map.keys(operators) ++ Map.keys(words)

    report = fn label, inputs ->
      {types, keys} = exercised(inputs)
      missing_terminals = Enum.reject(terminals -- @unreachable, &MapSet.member?(types, &1))
      missing_keys = Enum.reject(required, &MapSet.member?(keys, &1))

      IO.puts(
        "#{label}: #{length(inputs)} inputs; #{length(terminals) - length(@unreachable)} " <>
          "terminals, #{length(missing_terminals)} missing; #{length(required)} operators " <>
          "and words, #{length(missing_keys)} missing"
      )

      for t <- missing_terminals, do: IO.puts("  missing terminal #{inspect(t)}")
      for {t, v} <- missing_keys, do: IO.puts("  missing #{inspect(t)} #{inspect(v)}")
      missing_terminals ++ missing_keys
    end

    IO.puts("vocabulary: #{length(@core)} core tokens, #{length(full)} in all")
    IO.puts("operators: #{Enum.join(Enum.sort(binary), " ")}")
    IO.puts("unreachable terminals: #{Enum.map_join(@unreachable, " ", &inspect/1)}")
    full_inputs = sequence_texts(full, 2) ++ grid(binary) ++ spellings(names)

    if report.("full", full_inputs) != [] do
      IO.puts(:stderr, "the full vocabulary leaves terminals, operators or words out")
      System.halt(1)
    end

    if report.("core (control)", sequence_texts(@core, 2)) == [] do
      IO.puts(:stderr, "control: the core vocabulary misses nothing, so the check cannot tell")
      System.halt(1)
    end

    File.write!(out, :erlang.term_to_binary(vocabulary))
  end

  def main(["sequences", file, name, out, length, joiner]) do
    tokens = Map.fetch!(read(file), name)
    joiner = Map.fetch!(@joiners, joiner)
    write(out, Stream.map(sequences(tokens, String.to_integer(length)), &Enum.join(&1, joiner)))
  end

  def main(["sequences", file, name, out, length, joiner, count, seed]) do
    tokens = List.to_tuple(Map.fetch!(read(file), name))
    length = String.to_integer(length)
    # :exsss with a fixed seed is the same on every release and machine.
    :rand.seed(:exsss, {String.to_integer(seed), length, :erlang.phash2(joiner)})

    joiners =
      if joiner == "mixed",
        do: Map.values(@joiners) |> Enum.sort(),
        else: [Map.fetch!(@joiners, joiner)]

    Stream.repeatedly(fn ->
      Enum.map_join(1..length, fn position ->
        gap = if position == 1, do: "", else: Enum.random(joiners)
        gap <> elem(tokens, :rand.uniform(tuple_size(tokens)) - 1)
      end)
    end)
    |> Stream.take(String.to_integer(count))
    |> then(&write(out, &1))
  end

  def main(["grid", file, out]), do: write(out, grid(Map.fetch!(read(file), "operators")))
  def main(["spellings", file, out]), do: write(out, spellings(Map.fetch!(read(file), "names")))

  defp read(file), do: :erlang.binary_to_term(File.read!(file))

  # The terminals of Elixir's grammar: the atoms between `Terminals` and the
  # `.` that ends the declaration.
  defp terminals(grammar) do
    [_, rest] = String.split(grammar, ~r/^Terminals\s*$/m, parts: 2)
    [declaration | _] = String.split(rest, ~r/^\s*\.\s*$/m, parts: 2)

    declaration
    |> String.split()
    |> Enum.map(&(&1 |> String.trim("'") |> String.to_atom()))
  end

  # Every operator token: each string of one to four ASCII punctuation
  # characters that Elixir's tokenizer reads as a single token of an
  # operator terminal (`..._op`), keyed by {terminal, operator}, with its
  # shortest spelling.
  defp operators(terminals) do
    operator_types = Enum.filter(terminals, &String.ends_with?(Atom.to_string(&1), "_op"))
    punctuation = Enum.reject(?!..?~, &(&1 in ?0..?9 or &1 in ?A..?Z or &1 in ?a..?z))

    for n <- 1..4, chars <- strings(punctuation, n), reduce: %{} do
      found ->
        with [token] <- tokens(List.to_string(chars)),
             true <- elem(token, 0) in operator_types do
          Map.put_new(found, key(token), List.to_string(chars))
        else
          _ -> found
        end
    end
  end

  defp strings(alphabet, n) do
    Enum.reduce(1..n, [[]], fn _, prefixes ->
      for prefix <- prefixes, c <- alphabet, do: prefix ++ [c]
    end)
  end

  # Every reserved word: each word of the tokenizer's and grammar's sources
  # that Elixir's tokenizer reads as a single token other than a name, and
  # each pair of those that it reads as one (`not in`).
  defp words(src) do
    names = [:identifier, :paren_identifier, :bracket_identifier, :do_identifier]
    names = names ++ [:op_identifier, :kw_identifier, :alias]

    source =
      ["elixir_tokenizer.erl", "elixir_parser.yrl"]
      |> Enum.map_join("\n", &File.read!(Path.join(src, &1)))

    candidates =
      Regex.scan(~r/[a-z_][a-z0-9_]*/, source)
      |> List.flatten()
      |> Enum.uniq()
      |> Enum.sort()

    single =
      for word <- candidates, [token] <- [tokens(word)], elem(token, 0) not in names,
          into: %{},
          do: {key(token), word}

    reserved = Enum.sort(Map.values(single))

    for first <- reserved, second <- reserved, [token] <- [tokens("#{first} #{second}")],
        reduce: single,
        do: (found -> Map.put_new(found, key(token), "#{first} #{second}"))
  end

  # The reserved words that are operators.
  defp word_operators(words, terminals) do
    operator_types = Enum.filter(terminals, &String.ends_with?(Atom.to_string(&1), "_op"))
    for {{type, _}, word} <- words, type in operator_types, do: word
  end

  defp spellings_of(found), do: found |> Map.values() |> Enum.sort()

  # A token's terminal and, for an operator or reserved word, its value.
  defp key(token) do
    value = if tuple_size(token) >= 3 and is_atom(elem(token, 2)), do: elem(token, 2)
    {elem(token, 0), value}
  end

  # Elixir's tokens for `text`, in order; for text it rejects, the tokens it
  # read before the error.
  defp tokens(text) do
    result =
      try do
        :elixir_tokenizer.tokenize(String.to_charlist(text), 1, 1, [])
      rescue
        _ -> {:error}
      end

    case result do
      {:ok, _, _, _, tokens, _} -> Enum.reverse(tokens)
      error when is_list(elem(error, tuple_size(error) - 1)) -> Enum.reverse(elem(error, tuple_size(error) - 1))
      _ -> []
    end
  end

  # The terminals and keys of every token of `inputs`, including the tokens
  # of interpolations.
  defp exercised(inputs) do
    Enum.reduce(inputs, {MapSet.new(), MapSet.new()}, fn text, acc ->
      text |> tokens() |> collect(acc)
    end)
  end

  defp collect(tokens, acc) do
    Enum.reduce(tokens, acc, fn token, {types, keys} ->
      acc = {MapSet.put(types, elem(token, 0)), MapSet.put(keys, key(token))}
      token |> Tuple.to_list() |> Enum.reduce(acc, &collect_nested/2)
    end)
  end

  defp collect_nested(list, acc) when is_list(list) do
    Enum.reduce(list, acc, fn
      {_start, _end, inner}, acc when is_list(inner) -> collect(Enum.filter(inner, &is_tuple/1), acc)
      _, acc -> acc
    end)
  end

  defp collect_nested(_, acc), do: acc

  defp sequence_texts(tokens, max) do
    for length <- 1..max, joiner <- Map.values(@joiners), sequence <- sequences(tokens, length),
        do: Enum.join(sequence, joiner)
  end

  defp sequences(_tokens, 0), do: [[]]

  defp sequences(tokens, n) do
    Stream.flat_map(sequences(tokens, n - 1), fn rest -> Enum.map(tokens, &[&1 | rest]) end)
  end

  defp grid(operators) do
    binary =
      for o1 <- operators, o2 <- operators do
        ["a #{o1} b #{o2} c", "a #{o1}\nb #{o2}\nc"]
      end

    prefix =
      for u <- operators, o <- operators do
        ["#{u} a #{o} b", "a #{o} #{u} b", "#{u}a #{o} b", "a #{o} #{u}b"]
      end

    double = for u1 <- operators, u2 <- operators, do: "#{u1} #{u2} a"
    List.flatten([binary, prefix, double])
  end

  defp spellings(names) do
    for name <- names do
      ["&#{name}/2", "x.#{name}", "x.#{name}(1)", ":#{name}", "[#{name}: 1]", "#{name}(1)"]
    end
    |> List.flatten()
  end

  defp write(out, texts) do
    if String.ends_with?(out, ".bundle"), do: write_bundle(out, texts), else: write_files(out, texts)
  end

  defp write_bundle(out, texts) do
    File.mkdir_p!(Path.dirname(out))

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

  defp write_files(out, texts) do
    texts
    |> Stream.with_index()
    |> Enum.each(fn {text, index} ->
      dir = Path.join(out, Integer.to_string(div(index, 4000)))
      if rem(index, 4000) == 0, do: File.mkdir_p!(dir)
      File.write!(Path.join(dir, "#{index}.exs"), text <> "\n")
    end)
  end
end

Enumerate.main(System.argv())
