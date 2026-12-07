# Writes mutated copies of corpus files, the inputs of the parserMutations
# check, which compares ExNative's parser with pinned Elixir's beyond the
# corpus as written. Each copy applies one mutation of a KIND: `lines`
# deletes a line, duplicates it, swaps it with the next, joins it with the
# next or splits it at a random column; `chars` deletes, duplicates or swaps
# one character, or inserts a piece of punctuation or a keyword. Many of the
# copies are errors. Each copy's mutation depends only on the seed, the
# file's corpus path and the copy number, so adding a file changes no other
# file's mutations. It runs only in tests; nothing it produces ships.
#
#   elixir mutate.exs KIND SEED COPIES OUT NAME=DIR...

defmodule Mutate do
  @inserts ["(", ")", "[", "]", "{", "}", ",", ";", ":", ".", "=", "-", ">", "<", "|", "%", "#",
            "\"", "'", "\\", "do", "end", "fn", "when", "->", "<-", "::", "?", "@", "&", "^", "~",
            "!", " ", "\n", "\t", "<<", ">>", "//", "..", "|>", "=>", "\#{", "'''", ~s(""")]

  def main([kind, seed, copies, out | corpora]) when kind in ["lines", "chars"] do
    seed = String.to_integer(seed)
    copies = String.to_integer(copies)

    for corpus <- corpora,
        [name, dir] = String.split(corpus, "=", parts: 2),
        path <- Path.wildcard(Path.join(dir, "**/*.{ex,exs}")) |> Enum.sort(),
        units = units(kind, File.read!(path)),
        length(units) > 1,
        copy <- 1..copies do
      relative = Path.relative_to(path, dir)
      # phash2 is portable across Erlang releases and machines.
      :rand.seed(:exsss, {seed, :erlang.phash2({name, relative}), copy})
      target = Path.join([out, name, "#{relative}.#{copy}.exs"])
      File.mkdir_p!(Path.dirname(target))
      File.write!(target, units |> mutate(kind) |> Enum.join(separator(kind)))
    end
  end

  defp units("lines", text), do: String.split(text, "\n")
  defp units("chars", text), do: String.graphemes(text)

  defp separator("lines"), do: "\n"
  defp separator("chars"), do: ""

  defp mutate(units, kind) do
    index = :rand.uniform(length(units) - 1) - 1
    {before, [unit, next | rest]} = Enum.split(units, index)
    before ++ change(kind, unit, next, rest)
  end

  defp change("lines", line, next, rest) do
    case :rand.uniform(5) do
      1 -> [next | rest]
      2 -> [line, line, next | rest]
      3 -> [next, line | rest]
      4 -> [line <> " " <> String.trim_leading(next) | rest]
      5 -> split(line) ++ [next | rest]
    end
  end

  defp change("chars", char, next, rest) do
    case :rand.uniform(4) do
      1 -> [next | rest]
      2 -> [char, char, next | rest]
      3 -> [next, char | rest]
      4 -> [char, Enum.random(@inserts), next | rest]
    end
  end

  defp split(line) do
    case String.length(line) do
      0 -> [line]
      length ->
        {left, right} = String.split_at(line, :rand.uniform(length) - 1)
        [left, right]
    end
  end
end

Mutate.main(System.argv())
