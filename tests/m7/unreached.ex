
defmodule NativeUnreachedEnumerable do
  defstruct items: []

  def main do
    source = %NativeUnreachedEnumerable{items: System.argv()}
    words = Enum.filter(source, &Regex.match?(~r/^[0-9]+$/, &1))
    IO.puts(length(Enum.map(words, &String.graphemes/1)))
    IO.puts(340282366920938463463374607431768211456)
  end

  def loop(n), do: loop(n + 1)
end

defimpl Enumerable, for: NativeUnreachedEnumerable do
  def reduce(%NativeUnreachedEnumerable{items: items}, accumulator, reducer),
    do: Enumerable.List.reduce(items, accumulator, reducer)

  def count(_value), do: {:error, __MODULE__}
  def member?(_value, _item), do: {:error, __MODULE__}
  def slice(_value), do: {:error, __MODULE__}
end
