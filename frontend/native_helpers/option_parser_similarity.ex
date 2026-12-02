Code.require_file("../kernel_conditionals.exs", __DIR__)

defmodule ExNative.Native.OptionParserSimilarity do
  @moduledoc false
  import Kernel, except: [and: 2]
  import ExNative.Frontend.KernelConditionals, only: [and: 2]

  def distance(same, same), do: 1.0
  def distance(<<>>, _), do: 0.0
  def distance(_, <<>>), do: 0.0
  def distance(left, right) do
    first = String.graphemes(left)
    second = String.graphemes(right)
    left_size = length(first)
    right_size = length(second)
    width = max(1, div(max(left_size, right_size), 2))
    {paired, flags} = matches(first, indexed(second, 0, []), 0, width, [])
    case length(paired) do
      0 -> 0.0
      count ->
        swapped = mismatches(paired, ordered_matches(flags, []), 0)
        (count / left_size + count / right_size + (count - swapped / 2) / count) / 3
    end
  end

  defp indexed([], _, reversed), do: reverse(reversed, [])
  defp indexed([cluster | rest], position, reversed),
    do: indexed(rest, position + 1, [{position, cluster, false} | reversed])

  defp matches([], right, _, _, reversed), do: {reverse(reversed, []), right}
  defp matches([cluster | rest], right, index, width, reversed) do
    case select(right, cluster, index - width, index + width, []) do
      :none -> matches(rest, right, index + 1, width, reversed)
      {:matched, updated} -> matches(rest, updated, index + 1, width, [cluster | reversed])
    end
  end

  defp select([], _, _, _, _), do: :none
  defp select([{position, _, _} | _], _, _, upper, _) when position >= upper, do: :none
  defp select([{position, cluster, false} | tail], cluster, lower, upper, preceding)
       when position > lower and position < upper,
    do: {:matched, reverse(preceding, [{position, cluster, true} | tail])}
  defp select([current | tail], cluster, lower, upper, preceding),
    do: select(tail, cluster, lower, upper, [current | preceding])

  defp ordered_matches([], reversed), do: reverse(reversed, [])
  defp ordered_matches([{_, cluster, true} | rest], reversed), do: ordered_matches(rest, [cluster | reversed])
  defp ordered_matches([_ | rest], reversed), do: ordered_matches(rest, reversed)

  defp mismatches([], [], count), do: count
  defp mismatches([same | rest], [same | other], count), do: mismatches(rest, other, count)
  defp mismatches([_ | rest], [_ | other], count), do: mismatches(rest, other, count + 1)

  defp reverse([], acc), do: acc
  defp reverse([head | rest], acc), do: reverse(rest, [head | acc])
end
