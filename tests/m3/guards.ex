defmodule NativeTypeGuards do
  defguardp begins_with_a(value)
            when is_binary(value) and binary_part(value, 0, 1) === "A"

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
        "unaligned" ->
          <<_::1, payload::binary>> = <<1::1, "AB">>
          payload
        "empty" -> ""
        _ -> :other
      end

    IO.puts(bits(sample))
    IO.puts(prefix(sample))
    IO.puts(list_size(List.first(System.argv(), :none), System.argv()))
    IO.puts(bit_guards(sample))
    IO.puts(conjunction(input))
    IO.puts(guarded_prefix(sample))
  end

  def binary_part_arguments do
    {variant, source} = case System.argv() do
      ["pair", text] -> {:pair, text}
      ["pair"] -> {:pair, :not_binary}
      [text] -> {:triple, text}
      _ -> {:triple, :not_binary}
    end

    value = if variant === :pair do
      :erlang.binary_part(trace("source", source), {trace("start", 0), trace("length", 1)})
    else
      binary_part(trace("source", source), trace("start", 0), trace("length", 1))
    end
    IO.puts(value)
  end

  defp guarded_prefix(value) when begins_with_a(value) or value === :other, do: :accepted
  defp guarded_prefix(_), do: :rejected

  defp trace(label, value) do
    IO.puts(label)
    value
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
