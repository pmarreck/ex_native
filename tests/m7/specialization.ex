defmodule NativePrunedLayouts do
  def main do
    case Enum.reduce(System.argv(), 0, &extend/2) do
      sum when is_integer(sum) ->
        IO.puts(sum)
        IO.puts(0)

      {sum, count} ->
        IO.puts(sum)
        IO.puts(count)
    end
  end

  defp extend(word, acc) when is_integer(acc), do: {acc + byte_size(word), 1}
  defp extend(word, {sum, count}), do: {sum + byte_size(word), count + 1}
end
