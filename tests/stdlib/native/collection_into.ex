defmodule NativeIntoProbeCollector do
  defstruct [:name]
end

defimpl Collectable, for: NativeIntoProbeCollector do
  def into(%NativeIntoProbeCollector{name: name}) do
    IO.inspect({:open, name})
    {0, fn
      acc, {:cont, item} ->
        IO.inspect({:collected, name, acc, item})
        acc + item

      acc, :done ->
        IO.inspect({:done, name, acc})
        acc

      acc, :halt ->
        IO.inspect({:halt, name, acc})
        :ok
    end}
  end
end

defmodule NativeIntoContract do
  def main do
    IO.inspect(Enum.into(Range.new(1, 3), []))
    IO.inspect(Enum.into([1, 2, 3], [], &scale/1))
    map_snapshot(Enum.into([{:a, 3}, {:a, 4}, {:b, 5}], %{b: 1, c: 2}))
    map_snapshot(Enum.into([3, 4, 5], %{b: 1, c: 2}, &map_item/1))
    IO.inspect(Enum.into(["b", "c"], "a"))
    IO.inspect(Enum.into([<<1::size(1)>>, "b"], "a"))
    IO.inspect(Enum.sort(MapSet.to_list(Enum.into([1, 2, 2], MapSet.new([2, 3])))))
    IO.inspect(Enum.into(source(), %NativeIntoProbeCollector{name: :enum}))
    IO.inspect(Enum.into([1, 2, 3], %NativeIntoProbeCollector{name: :transform}, &scale/1))
    enum_error()

    stream = Stream.into(source(), %NativeIntoProbeCollector{name: :stream}, &scale/1)
    IO.puts("into:constructed")
    IO.inspect(Enum.take(stream, 2))
    {:suspended, [], resume} = Enumerable.reduce(stream, {:suspend, []}, &collect_one/2)
    IO.puts("into:suspended")
    {:suspended, [1], resume} = resume.({:cont, []})
    IO.puts("into:resumed")
    {:halted, [1]} = resume.({:halt, [1]})
    IO.puts("into:halted")
    IO.inspect(Enum.to_list(Stream.into([3, 4, 5], [])))
    stream_error()
    :ok
  end

  defp map_snapshot(map) do
    IO.inspect({map_size(map), Map.fetch!(map, :a), Map.fetch!(map, :b), Map.fetch!(map, :c)})
  end

  defp enum_error do
    Enum.into(source(), %NativeIntoProbeCollector{name: :enum_error}, &fail/1)
  rescue
    error in RuntimeError -> IO.puts(Exception.message(error))
  end

  defp stream_error do
    stream = Stream.into(source(), %NativeIntoProbeCollector{name: :stream_error}, &fail/1)
    Enum.to_list(stream)
  rescue
    error in RuntimeError -> IO.puts(Exception.message(error))
  end

  defp source do
    Stream.resource(
      fn -> IO.puts("input:open"); 1 end,
      fn
        4 -> {:halt, 4}
        item -> IO.inspect({:input, item}); {[item], item + 1}
      end,
      fn last -> IO.inspect({:input_closed, last}) end
    )
  end

  defp scale(item), do: item * 10
  defp map_item(item), do: {:a, item}
  defp fail(2), do: :erlang.error(RuntimeError.exception("collectable failure"))
  defp fail(item), do: item
  defp collect_one(item, acc), do: {:suspend, [item | acc]}
end
