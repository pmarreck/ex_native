# Run-length encoding from elixir-snippets at b2f43ca.
defmodule RLE do

  def encode(list), do: _encode(list, [])

  defp _encode([], result), do: Enum.reverse(result)

  defp _encode([ a, a | tail ], result) do
    _encode( [ {a, 2} | tail ], result )
  end

  defp _encode([ {a, n}, a | tail ], result) do
    _encode( [ {a, n+1} | tail ], result )
  end

  defp _encode([ a | tail], result) do
    _encode( tail, [ a | result ] )
  end

  def decode(list), do: _decode(list, [])

  defp _decode([], result), do: Enum.reverse(result)

  defp _decode([{_, 0} | tail ], result) do
    _decode(tail, result)
  end

  defp _decode([{a, n} | tail ], result) do
    _decode([{a, n-1} | tail], [ a | result ] )
  end

  defp _decode([a | tail ], result) do
    _decode( tail, [ a | result ] )
  end

end

defmodule NativeRle do
  def main do
    values = Enum.map(System.argv(), &String.to_integer/1)
    encoded = RLE.encode(values)
    IO.puts("encoded")
    Enum.each(encoded, &print_run/1)
    IO.puts("decoded")
    Enum.each(RLE.decode(encoded), &print_run/1)
  end

  defp print_run({value, count}) do
    IO.puts(Integer.to_string(value) <> ":" <> Integer.to_string(count))
  end

  defp print_run(value) when is_integer(value), do: IO.puts(value)
end
