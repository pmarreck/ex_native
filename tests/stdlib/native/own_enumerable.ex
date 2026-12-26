defmodule OwnEnumerable do
  # Elixir takes any function of two arguments as an enumerable. ExNative
  # rejects it here, whether or not the program also has a stream.
  def alone, do: IO.inspect(Enum.reduce(source(), 0, fn n, sum -> n + sum end))

  def beside_stream do
    IO.inspect(Enum.to_list(Stream.map([1], fn n -> n end)))
    alone()
  end

  defp source do
    fn {:cont, acc}, reducer ->
      {:cont, next} = reducer.(3, acc)
      {:done, next}
    end
  end
end
