defmodule StreamStatefulContract do
  def main do
    IO.puts("each defers effects")
    stream = Stream.each(source([1, 2, 3]), fn item -> IO.inspect({:callback, item}) end)
    IO.puts("constructed")
    suspend_inside(stream)

    IO.puts("dedup exact term order")
    IO.inspect(Enum.take(Stream.dedup(source([1, 1, 1.0, 1.0, 1, 2])), 3))
    IO.puts("dedup mapped key")
    suspend_inside(Stream.dedup_by(source([1, 3, 4, 2, 5]), fn item ->
      IO.inspect({:key, item})
      rem(item, 2)
    end))

    IO.puts("unseeded scan")
    suspend_inside(Stream.scan(source([1, 2, 3]), &scan/2))
    IO.puts("seeded scan")
    IO.inspect(Enum.take(Stream.scan(source([1, 2, 3]), 10, &scan/2), 2))
    IO.inspect(Enum.take(Stream.scan([], 10, &scan/2), 2))

    IO.puts("periodic drop")
    IO.inspect(Enum.take(Stream.drop_every(source([1, 2, 3, 4]), 0), 2))
    IO.inspect(Enum.take(Stream.drop_every(source([1, 2, 3, 4]), 1), 2))
    IO.inspect(Enum.take(Stream.drop_every(source([1, 2, 3, 4]), 2), 2))
    IO.puts("periodic take")
    IO.inspect(Enum.take(Stream.take_every(source([1, 2, 3, 4]), 0), 2))
    IO.inspect(Enum.take(Stream.take_every(source([1, 2, 3, 4]), 1), 2))
    suspend_inside(Stream.take_every(source([1, 2, 3, 4, 5]), 2))
    IO.puts("periodic map")
    IO.inspect(Enum.take(Stream.map_every(source([1, 2, 3, 4]), 0, &map_item/1), 2))
    IO.inspect(Enum.take(Stream.map_every(source([1, 2, 3, 4]), 1, &map_item/1), 2))
    suspend_inside(Stream.map_every(source([1, 2, 3, 4]), 2, &map_item/1))
  end

  defp source(items) do
    Stream.resource(
      fn -> IO.puts("start"); items end,
      fn
        [] -> IO.puts("completed"); {:halt, []}
        [item | rest] -> IO.inspect({:emit, item}); {[item], rest}
      end,
      fn state -> IO.inspect({:close, state}) end
    )
  end

  defp suspend_inside(stream) do
    IO.inspect({(case stream do %Stream{} -> true; _ -> false end), Enumerable.count(stream)})
    {:suspended, [first], resume} = Enumerable.reduce(stream, {:cont, []}, &suspend_item/2)
    IO.inspect({:first, first})
    {:suspended, [second], resume} = resume.({:cont, []})
    IO.inspect({:second, second})
    {:halted, []} = resume.({:halt, []})
    IO.puts("halted")
  end

  defp suspend_item(item, acc), do: {:suspend, [item | acc]}

  defp scan(item, previous) do
    IO.inspect({:scan, item, previous})
    item + previous
  end

  defp map_item(item) do
    IO.inspect({:map, item})
    10 * item
  end
end
