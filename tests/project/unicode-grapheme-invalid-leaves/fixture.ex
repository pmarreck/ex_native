defmodule NativeUnicodeGraphemeInvalidLeaves do
  def main do
    observe(:singleton, [:invalid])
    observe(:invalid_after_integer, [?a, :invalid])
    observe(:invalid_before_malformed_binary, [:invalid, <<255>>])
    observe(:malformed_binary_before_invalid, [<<255>>, :invalid])
    observe(:malformed_nested, [[<<255>>, :invalid], [?b]])
    observe(:invalid_after_nested_integer, [[?a], :invalid])
    observe(:unexamined_term, [?\n, :invalid])
    observe(:unexamined_nested_term, [[?\n, :invalid], ?b])
    observe(:unexamined_bad_bytes_and_term, [[?\n], <<255>>, :invalid])
    observe(:unexamined_float, [?\n, 1.25])
    observe(:unexamined_tuple, [?\n, {:invalid, <<4>>}])
    observe(:unexamined_map, [?\n, %{invalid: true}])
    IO.puts("completed")
  end

  defp observe(label, input) do
    result =
      try do
        {:ok, :unicode_util.gc(input)}
      catch
        :error, reason -> {:error, reason}
      end

    IO.inspect({label, result})
  end
end
