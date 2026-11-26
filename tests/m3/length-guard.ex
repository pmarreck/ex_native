defmodule NativeLengthGuard do
  def main do
    value = source(System.argv())

    case value do
      items when 0 < length(items) ->
        IO.puts(Enum.join(value, ":"))
        IO.puts(Enum.join(items, "/"))

      items when not (length(items) > 0) ->
        IO.inspect({:empty, length(value)})

      _ ->
        IO.puts("length failed")
    end

    case value do
      items when is_tuple(items) or length(items) > 0 ->
        IO.puts("tuple or nonempty list")

      _ ->
        IO.puts("other")
    end
  end

  defp source(["list" | words]), do: words
  defp source(["linked", word]), do: [word, "last"]
  defp source(["improper", word]), do: [word | :stop]
  defp source(["tuple", word]), do: {:tuple, word}
  defp source(_), do: []
end
