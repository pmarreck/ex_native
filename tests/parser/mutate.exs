# Writes mutated copies of corpus files, the inputs of the parserMutations
# check, which compares ExNative's parser with pinned Elixir's beyond the
# corpus as written: each copy applies one line-level mutation (delete,
# duplicate, swap with the next, join with the next, or split at a random
# column), and many of them are errors. Each copy's mutation depends only
# on the seed, the file's corpus path and the copy number, so adding a file
# changes no other file's mutations. It runs only in tests; nothing it
# produces ships.
#
#   elixir mutate.exs SEED COPIES OUT NAME=DIR...

defmodule Mutate do
  def main([seed, copies, out | corpora]) do
    seed = String.to_integer(seed)
    copies = String.to_integer(copies)

    for corpus <- corpora,
        [name, dir] = String.split(corpus, "=", parts: 2),
        path <- Path.wildcard(Path.join(dir, "**/*.{ex,exs}")) |> Enum.sort(),
        lines = path |> File.read!() |> String.split("\n"),
        length(lines) > 1,
        copy <- 1..copies do
      relative = Path.relative_to(path, dir)
      # phash2 is portable across Erlang releases and machines.
      :rand.seed(:exsss, {seed, :erlang.phash2({name, relative}), copy})
      target = Path.join([out, name, "#{relative}.#{copy}.exs"])
      File.mkdir_p!(Path.dirname(target))
      File.write!(target, lines |> mutate() |> Enum.join("\n"))
    end
  end

  defp mutate(lines) do
    index = :rand.uniform(length(lines) - 1) - 1
    {before, [line, next | rest]} = Enum.split(lines, index)

    before ++
      case :rand.uniform(5) do
        1 -> [next | rest]
        2 -> [line, line, next | rest]
        3 -> [next, line | rest]
        4 -> [line <> " " <> String.trim_leading(next) | rest]
        5 -> split(line) ++ [next | rest]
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
