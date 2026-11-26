defmodule Enumerable.Range do
  def reduce(_source, _command, _callback), do: {:done, ["shadowed"]}
end

defmodule NativeSourceEnumerableRange do
  def main do
    source = 1..2
    results = for item <- source, do: item
    IO.inspect(results)
    IO.inspect(Enum.reduce(source, 0, fn item, _previous -> item end))
    IO.inspect(Enumerable.Range.reduce(source, {:cont, []}, fn _item, acc -> {:cont, acc} end))
  end
end
