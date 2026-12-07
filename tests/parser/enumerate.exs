# Writes the bounded exhaustive inputs of the parserEnumeration check, which
# compares ExNative's parser with pinned Elixir's on every short input: each
# sequence of LENGTH tokens from a vocabulary covering the terminals of
# Elixir's grammar (names, literals, operators, brackets, separators and
# reserved words), joined by JOINER (space, none or newline), one file each,
# in directories of 4,000. Short inputs sit on the grammar's boundaries,
# where differences in precedence, adjacency and line rules show. Given
# COUNT and SEED, it writes COUNT sequences drawn at random instead, and
# JOINER may be `mixed`, choosing a joiner at each gap. The output depends
# only on the arguments. It runs only in tests; nothing it produces ships.
#
#   elixir enumerate.exs OUT LENGTH JOINER [COUNT SEED]

defmodule Enumerate do
  @tokens ~w(a B :c 1 2.0 "s" 'q' ?x true nil @ &1 x: + - * / ++ <> == < && || ! not in |> <- \\\\ :: | => = ^ & .. ... // when -> ( \) [ ] { } %{ % << >> , ; . : do end fn)

  @joiners %{"space" => " ", "none" => "", "newline" => "\n"}

  def main([out, length, joiner]) do
    length = String.to_integer(length)
    joiner = Map.fetch!(@joiners, joiner)
    write(out, Stream.map(sequences(length), &Enum.join(&1, joiner)))
  end

  def main([out, length, joiner, count, seed]) do
    length = String.to_integer(length)
    # :exsss with a fixed seed is the same on every release and machine.
    :rand.seed(:exsss, {String.to_integer(seed), length, :erlang.phash2(joiner)})
    joiners = if joiner == "mixed", do: Map.values(@joiners) |> Enum.sort(), else: [Map.fetch!(@joiners, joiner)]
    tokens = List.to_tuple(@tokens)

    Stream.repeatedly(fn ->
      Enum.map_join(1..length, fn position ->
        gap = if position == 1, do: "", else: Enum.random(joiners)
        gap <> elem(tokens, :rand.uniform(tuple_size(tokens)) - 1)
      end)
    end)
    |> Stream.take(String.to_integer(count))
    |> then(&write(out, &1))
  end

  defp write(out, texts) do
    texts
    |> Stream.with_index()
    |> Enum.each(fn {text, index} ->
      dir = Path.join(out, Integer.to_string(div(index, 4000)))
      if rem(index, 4000) == 0, do: File.mkdir_p!(dir)
      File.write!(Path.join(dir, "#{index}.exs"), text <> "\n")
    end)
  end

  defp sequences(0), do: [[]]

  defp sequences(n) do
    Stream.flat_map(sequences(n - 1), fn rest -> Enum.map(@tokens, &[&1 | rest]) end)
  end
end

Enumerate.main(System.argv())
