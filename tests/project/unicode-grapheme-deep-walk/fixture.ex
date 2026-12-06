defmodule NativeUnicodeGraphemeDeepWalk do
  # Each walk feeds the remainder of one :unicode_util.gc/1 result back into the
  # next call, as :string.slice/2,3 does. The binary and improper inputs make the
  # argument a union with deep chardata layouts, so invalid leaves must survive
  # that layout with their exact terms.
  def main do
    walk(:binary, "ab")
    walk(:improper_binary, [?a | "éZ"])
    walk(:split_cluster, [[101], <<0xCC, 0x81>>, [?Z]])
    walk(:invalid_after_nested_integer, [[?a], :invalid])
    walk(:nested_lookahead_invalid, [[?a], ?b, :invalid])
    walk(:nested_improper_then_invalid, [[?a | "b"], :invalid])
    walk(:unexamined_term, [?\n, :invalid])
    walk(:unexamined_nested_term, [[?\n, :invalid], ?b])
    walk(:unexamined_improper_then_term, [?\n, [?a | "é"], :invalid])
    walk(:malformed_binary_before_invalid, [<<255>>, :invalid])
    walk(:malformed_nested, [[<<255>>, :invalid], [?b]])
    walk(:unexamined_float, [?\n, 1.25])
    walk(:unexamined_tuple, [?\n, {:invalid, <<4>>}])
    walk(:unexamined_map, [?\n, %{invalid: true}])
    walk(:control_before_invalid_tail, [?\n | :invalid])
    walk(:plain_prefix_invalid_tail, [?a | :invalid])
    walk(:malformed_before_invalid_tail, [<<255>> | :invalid])
    walk(:nested_control_invalid_tail, [[?\n | :invalid], ?b])
    walk(:nested_prefix_invalid_tail, [[?a | :invalid], ?b])
    walk(:control_before_float_tail, [?\n | 1.5])
    walk(:control_before_tuple_tail, [?\n | {:end}])
    IO.puts("completed")
  end

  # The first raw result shows typed improper terminals such as [10 | :invalid].
  defp walk(label, input), do: IO.inspect({label, first(input), steps(input, 0)})

  defp first(input) do
    try do
      {:ok, :unicode_util.gc(input)}
    catch
      :error, reason -> {:raised, reason}
    end
  end

  defp steps(_input, 8), do: [:limit]

  defp steps(input, count) do
    case next(input) do
      {:cluster, cluster, rest} -> [cluster | steps(rest, count + 1)]
      outcome -> [outcome]
    end
  end

  # The handler stays outside the recursion, and hd/tl replace a
  # [cluster | rest] pattern as in the native :string.slice/2,3 helper. Both
  # avoid separate compiler limitations (EXN-TYPE-UNRESOLVED, EXN-PATTERN).
  defp next(input) do
    try do
      case :unicode_util.gc(input) do
        [] -> :done
        {:error, rest} -> {:error, rest}
        result when is_list(result) -> {:cluster, hd(result), tl(result)}
      end
    catch
      :error, reason -> {:raised, reason}
    end
  end
end
