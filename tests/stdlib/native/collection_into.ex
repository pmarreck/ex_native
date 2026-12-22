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
    pairs = [{:name, :cache}, {:failure, {:timeout, [1, 2]}}, {:name, "worker"}]
    IO.inspect(:maps.from_list(pairs), custom_options: [sort_maps: true])
    IO.inspect(Enum.into(pairs, %{name: 42, untouched: "ok"}), custom_options: [sort_maps: true])
    collected = for pair <- pairs, into: %{kept: 7}, do: pair
    IO.inspect(collected, custom_options: [sort_maps: true])
    mixed = [{1, 42}, {:flag, false}, {"cache", 21}, {1, "last"}]
    result = :maps.from_list(mixed)
    IO.inspect({Map.fetch!(result, 1), Map.fetch!(result, :flag), Map.fetch!(result, "cache")})
    collect_seeds()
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

  defp collect_seeds do
    for flag <- [true, false] do
      seed = if flag, do: %{kept: "one"}, else: %{1 => :one}
      pairs = [{:v, 3}, {"b", 2.0}, {:v, "last"}]
      show(for item <- pairs, into: seed, do: item)
      show(Enum.into(pairs, seed))
      other = if flag, do: {:a, 2}, else: {"b", 3.0}
      nested = if flag, do: other, else: {1, :data}
      show(:maps.from_list([nested, other, {:v, "last"}]))
    end
    tagged = :maps.from_list([{:__struct__, :x}, {"b", 2.0}])
    IO.inspect({Map.get(tagged, :__struct__), Map.get(tagged, "b")})
  end

  defp show(map), do: IO.inspect(map, custom_options: [sort_maps: true])

  def invalid_entry, do: :maps.from_list([{:a, 1}, :bad, {:b, true}])
  def invalid_arity, do: :maps.from_list([{:a, 1}, {:bad, 1, 2}])

  def invalid_seed do
    for flag <- [true, false] do
      seed = if flag, do: %{a: "b"}, else: 42
      for pair <- [{:ok, 1}], into: seed, do: pair
    end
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
