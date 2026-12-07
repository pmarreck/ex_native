# Writes the bounded exhaustive inputs of the parserEnumeration check, which
# compares ExNative's parser with pinned Elixir's on every short input: each
# sequence of LENGTH tokens from a vocabulary covering the terminals of
# Elixir's grammar (names, literals, operators, brackets, separators and
# reserved words), joined by JOINER (space, none or newline), one file each,
# in directories of 4,000. Short inputs sit on the grammar's boundaries,
# where differences in precedence, adjacency and line rules show. The output
# depends only on the arguments. It runs only in tests; nothing it produces
# ships.
#
#   elixir enumerate.exs OUT LENGTH JOINER

defmodule Enumerate do
  @tokens ~w(a B :c 1 2.0 "s" 'q' ?x true nil @ &1 x: + - * / ++ <> == < && || ! not in |> <- \\\\ :: | => = ^ & .. ... // when -> ( \) [ ] { } %{ % << >> , ; . : do end fn)

  def main([out, length, joiner]) do
    length = String.to_integer(length)
    joiner = %{"space" => " ", "none" => "", "newline" => "\n"} |> Map.fetch!(joiner)

    sequences(length)
    |> Stream.with_index()
    |> Enum.each(fn {tokens, index} ->
      dir = Path.join(out, Integer.to_string(div(index, 4000)))
      if rem(index, 4000) == 0, do: File.mkdir_p!(dir)
      File.write!(Path.join(dir, "#{index}.exs"), Enum.join(tokens, joiner) <> "\n")
    end)
  end

  defp sequences(0), do: [[]]

  defp sequences(n) do
    Stream.flat_map(sequences(n - 1), fn rest -> Enum.map(@tokens, &[&1 | rest]) end)
  end
end

Enumerate.main(System.argv())
