defmodule NativeReverseValueOrder do
  def compare(left, right) when left > right, do: :lt
  def compare(left, right) when left < right, do: :gt
  def compare(_left, _right), do: :eq
end

defmodule NativeModuleOrderContract do
  def main do
    IO.inspect(Enum.sort([2, 4, 1], NativeReverseValueOrder))
    IO.inspect(Enum.sort([2, 4, 1], {:asc, NativeReverseValueOrder}))
    IO.inspect(Enum.sort([2, 4, 1], {:desc, NativeReverseValueOrder}))
    IO.inspect(Enum.sort([{2, :b}, {2, :a}, {1, :z}]))
    IO.inspect(Enum.sort([1.1, 2.0, 0.5]))
    IO.inspect(Enum.sort(Range.new(6, 1, -2)))
    items = [{:last, 1}, {:first, 3}, {:second, 3}, {:middle, 2}]
    IO.inspect(Enum.sort_by(items, &key/1, NativeReverseValueOrder))
    IO.inspect(Enum.sort_by(items, &key/1, {:desc, NativeReverseValueOrder}))
    IO.inspect(Enum.sort(Stream.map([2, 4, 1], &effect/1)))
  end

  defp key({name, value}) do
    IO.inspect({:key, name})
    value
  end

  defp effect(value) do
    IO.inspect({:value, value})
    value
  end
end
