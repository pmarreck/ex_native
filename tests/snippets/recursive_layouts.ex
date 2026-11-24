# Matrix.transpose/1 from elixir-snippets at 09f7a6c.
defmodule Matrix do

  # this crazy clever algorithm hails from
  # http://stackoverflow.com/questions/5389254/transposing-a-2-dimensional-matrix-in-erlang
  # and is apparently from the Haskell stdlib. I implicitly trust Haskellers.
  def transpose([[x | xs] | xss]) do
    [[x | (for [h | _] <- xss, do: h)] | transpose([xs | (for [_ | t] <- xss, do: t)])]
  end
  def transpose([[] | xss]), do: transpose(xss)
  def transpose([]), do: []

end

# Distance-one edits from elixir-snippets at e1912ca.
defmodule DamerauLevenshtein do

  def distance_1?(example, ideal) do
    regex = generate_dl1_regex(ideal)
    String.match?(example, regex)
  end

  def generate_dl1_regex_str(str) do
    inner_regex_string =
    every_transposition_combination(str) ++
    every_insertion_combination(str) ++
    every_deletion_or_substitution_combination(str)
    |> Enum.join("|")
    "^(?>" <> str <> "|" <> inner_regex_string <> ")$"
  end

  def generate_dl1_regex(str) do
    generate_dl1_regex_str(str)
    |> Regex.compile!
  end

  def every_transposition_combination(word) do
    transpositions(word) |> Enum.reverse
  end

  defp transpositions(word) do
    transpositions([], String.graphemes(word))
    |> Enum.map(&to_word/1)
  end

  defp transpositions(left, [a , b | rest]=_right) do
    transposed = {left, [b, a | rest]}
    [transposed | transpositions([a|left], [b|rest])]
  end

  defp transpositions(_, _), do: []

  defp to_word({left, right}) do
    Enum.join(Enum.reverse(left)) <> Enum.join(right)
  end

  def every_insertion_combination(word) do
    (["." <> word] ++
    insertions(word) ++
    [word <> "."])
    |> Enum.reverse
  end

  defp insertions(word) do
    insertions([], String.graphemes(word))
    |> Enum.map(&to_word/1)
  end

  defp insertions(left, [a , b | rest]=_right) do
    inserted = {left, [a, ".", b | rest]}
    [inserted | insertions([a | left], [b | rest])]
  end
  defp insertions(_, _), do: []

  def every_deletion_or_substitution_combination(word) do
    deletions_substitutions(word)
    |> Enum.reverse
  end

  defp deletions_substitutions(word) do
    deletions_substitutions([], String.graphemes(word))
    |> Enum.map(&to_word/1)
  end

  defp deletions_substitutions(left, [a | rest]=_right) do
    deleted = {left, [".?" | rest]}
    [deleted | deletions_substitutions([a | left], rest)]
  end

  defp deletions_substitutions(_, _), do: []

end

defmodule NativeRecursiveSnippets do
  def transpose do
    System.argv()
    |> Enum.map(fn row -> row |> String.split() |> Enum.map(&String.to_integer/1) end)
    |> Matrix.transpose()
    |> Enum.each(fn column ->
      IO.puts("column")
      Enum.each(column, &IO.puts/1)
    end)
  end

  def distance_one do
    [ideal | words] = System.argv()
    IO.puts(DamerauLevenshtein.generate_dl1_regex_str(ideal))
    for word <- words, do: IO.puts(DamerauLevenshtein.distance_1?(word, ideal))
  end
end
