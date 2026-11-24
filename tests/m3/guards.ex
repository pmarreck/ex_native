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
  end

  defp select(value) when is_integer(value), do: Integer.to_string(value, 16)
  defp select(value) when is_binary(value), do: byte_size(value)
  defp select(_), do: :unexpected

  defp classify(value) when is_boolean(value), do: :boolean
  defp classify(value) when is_atom(value), do: :atom

  defp observed do
    IO.puts("evaluated")
    "bytes"
  end
end
