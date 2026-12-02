defmodule StreamCompositionContract do
  def main do
    IO.puts("transform three")
    output(Stream.transform([1, 2, 3], 4, fn item, acc ->
      IO.inspect({:step, item, acc})
      {[item + acc], item + acc}
    end), 2)

    IO.puts("transform four")
    output(Stream.transform(source(:outer, [1, 2, 3]),
      fn -> IO.puts("opened"); 0 end,
      fn item, state -> {[item * 2], state + item} end,
      fn state -> IO.inspect({:closed, state}) end), 2)

    IO.puts("flat map")
    output(Stream.flat_map(source(:left, [1, 2, 3]), fn item ->
      source(:right, [item, item * 10])
    end), 3)

    IO.puts("concat one")
    output(Stream.concat([[1, 2], [], [3, 4]]), 9)

    IO.puts("concat two")
    output(Stream.concat(source(:first, [1, 2]), source(:second, [3, 4])), 3)

    IO.puts("intersperse")
    output(Stream.intersperse(source(:inter, [1, 2, 3]), :separator), 4)
    output(Stream.intersperse([], :separator), 2)
  end

  defp output(stream, count) do
    IO.inspect({is_function(stream, 2), Enumerable.count(stream), Enumerable.slice(stream)})
    IO.inspect(Enum.take(stream, count))
  end

  defp source(label, list) do
    Stream.resource(fn -> IO.inspect({:start, label}); list end, fn
      [] -> IO.inspect({:done, label}); {:halt, []}
      [item | rest] -> IO.inspect({:item, label, item}); {[item], rest}
    end, fn state -> IO.inspect({:cleanup, label, state}) end)
  end
end
