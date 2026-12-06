defmodule NativeErlangStringSliceReference do
  def main do
    tail(:empty_binary, "", 0)
    tail(:empty_list, [], 0)
    tail(:binary, "Aé👩‍💻\r\nZ", 2)
    tail(:combining_list, [65, 101, 769, 90], 2)
    tail(:nested_zero, [[65], "éZ"], 0)
    tail(:nested_boundary, [[65], "éZ"], 1)
    tail(:split_cluster, [[101], <<0xCC, 0x81>>, [?Z]], 1)
    tail(:improper_binary, [?a | "éZ"], 1)
    tail(:beyond_binary, "x", 4)
    tail(:unknown_zero, :other, 0)
    tail(:invalid_start, "x", -1)
    tail(:non_integer_start, "x", 0.0)
    tail(:malformed_first_byte, <<255, ?x>>, 1)
    tail(:malformed_after_ascii, <<?a, 255>>, 1)
    tail(:malformed_zero, <<255>>, 0)
    tail(:invalid_nested, [[?a], :invalid], 3)

    take(:binary_prefix, "Aé👩‍💻\r\nZ", 0, 3)
    take(:binary_mid, "Aé👩‍💻\r\nZ", 2, 2)
    take(:binary_crlf, "\r\nx", 0, 1)
    take(:overshoot, "Ωx", 1, 0x100000000000000000000)
    take(:nested_to_list, [[65], "éZ"], 0, 9)
    take(:binary_remainder, [[65], "éZ"], 1, 1)
    take(:split_cluster, [[101], <<0xCC, 0x81>>, [?Z]], 0, 1)
    take(:improper_binary, [?a | "éZ"], 0, 2)
    take(:no_cluster, [[], ""], 0, 2)
    take(:infinity, [[65], "éZ"], 1, :infinity)
    take(:zero_length_unknown_start, "x", :other, 0)
    take(:zero_length_unknown_input, :other, :other, 0)
    take(:invalid_negative_length, "x", 0, -1)
    take(:invalid_other_length, "x", 0, :other)
    take(:malformed_first_byte, <<255>>, 0, 1)
    take(:malformed_after_ascii, <<?a, 255>>, 0, 1)
    take(:malformed_after_two_ascii, <<?a, ?b, 255>>, 0, 1)
    take(:malformed_tail_list, [?a, <<255>>], 0, 2)
    take(:unknown_list_tail, [?a | :invalid], 0, 2)
    IO.puts("completed")
  end

  defp tail(label, value, start) do
    try do
      write({:tail, label, :string.slice(value, start)})
    catch
      class, reason -> write({:tail, label, class, reason})
    end
  end

  defp take(label, value, start, count) do
    try do
      write({:take, label, :string.slice(value, start, count)})
    catch
      class, reason -> write({:take, label, class, reason})
    end
  end

  defp write(term), do: IO.puts(Kernel.inspect(term, charlists: :as_lists, limit: :infinity))
end
