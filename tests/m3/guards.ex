defmodule NativeTypeGuards do
  def main do
    IO.puts(select(List.first(System.argv(), 41)))
    IO.puts(classify(true))
    IO.puts(classify(:atom))
    IO.puts(is_binary(observed()))
    IO.puts(is_bitstring(<<1::1>>))
    IO.puts(is_binary(<<1::1>>))
    IO.puts(is_number(1.25))
    IO.puts(is_list([]))
    IO.puts(is_tuple({}))
    IO.puts(is_map(%{}))

    input = List.first(System.argv(), :none)
    sample =
      case input do
        :none -> <<5::3, 3::2>>
        "bytes" -> "AB"
        _ -> :other
      end

    IO.puts(bits(sample))
    IO.puts(prefix(sample))
    IO.puts(list_size(List.first(System.argv(), :none), System.argv()))
    IO.puts(bit_guards(sample))
    IO.puts(conjunction(input))
  end

  defp select(value) when is_integer(value), do: Integer.to_string(value, 16)
  defp select(value) when is_binary(value), do: byte_size(value)
  defp select(_), do: :unexpected

  defp classify(value) when is_boolean(value), do: :boolean
  defp classify(value) when is_atom(value), do: :atom

  defp bits(value) when is_bitstring(value), do: bit_size(value)
  defp bits(_), do: :other

  defp bit_guards(value) when is_binary(value) when is_bitstring(value), do: bit_size(value)
  defp bit_guards(_), do: :other

  defp conjunction(input) do
    value = case input do
      :none -> {27, "AB"}
      "bytes" -> {"bytes", 1}
      _ -> {10, :other}
    end

    case value do
      {number, bytes} when is_integer(number) and is_binary(bytes) ->
        IO.puts(Integer.to_string(number, 16))
        byte_size(bytes)
      _ ->
        :other
    end
  end

  defp prefix(<<5::3, rest::bitstring>>), do: bit_size(rest)
  defp prefix(<<first::8, _::binary>>), do: first
  defp prefix(_), do: :other

  defp list_size(input, argv) do
    value = case input do
      :none -> [1, 2, 3]
      "bytes" -> argv
      _ -> :other
    end

    case value do
      list when is_list(list) -> length(list)
      _ -> :other
    end
  end

  defp observed do
    IO.puts("evaluated")
    "bytes"
  end
end
