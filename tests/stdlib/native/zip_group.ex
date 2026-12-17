defmodule NativeZipGroupContract do
  def main do
    IO.inspect(List.zip([[1, 2], [:a, :b]]))
    IO.inspect(List.zip([tuple_source(), [1, 2], {4, 5, 6}]))
    IO.inspect(List.zip([]))
    IO.inspect(List.zip([[1], {}]))
    IO.inspect(Enum.zip([[1, 2], [3, 4], [5, 6, 7]]))
    IO.inspect(Enum.zip([[:a, :b], [:c, :d]]))
    IO.inspect(Enum.zip([]))
    IO.inspect(Enum.zip_with([[1, 2], [3, 4], [5, 6, 7]], &Enum.sum/1))
    IO.inspect(Enum.zip_reduce([[1, 2], [], [5, 6, 7]], 9, &row_sum/2))
    IO.inspect(Enum.zip_reduce([[1, 2], [3, 4], [5, 6, 7]], 9, &row_sum/2))
    IO.inspect(Enum.zip_with(outer(), &Enum.sum/1))
    IO.inspect(Enum.to_list(Stream.zip([[1, 2], [3, 4], [5, 6, 7]])))
    IO.inspect(Enum.to_list(Stream.zip([])))

    stream = Stream.zip_with([source(:long, 4), source(:short, 2), source(:last, 4)], &Enum.sum/1)
    IO.puts("zip:constructed")
    IO.inspect(Enum.to_list(stream))
    IO.inspect(Enum.take(stream, 1))
    {:suspended, 7, resume} = Enumerable.reduce(stream, {:suspend, 7}, &collect/2)
    IO.puts("zip:suspended")
    {:suspended, 10, resume} = resume.({:cont, 7})
    IO.puts("zip:resumed")
    {:halted, 10} = resume.({:halt, 10})
    IO.puts("zip:halted")
    fail_mapper()
    :ok
  end

  defp tuple_source do
    IO.puts("one tuple")
    {10, 20, 30}
  end

  defp row_sum(items, acc), do: Enum.sum(items) + acc
  defp collect(item, acc), do: {:suspend, item + acc}

  defp source(label, count) do
    Stream.resource(
      fn -> IO.inspect({:start, label}); 1 end,
      fn
        item when item > count -> {:halt, item}
        item -> IO.inspect({:read, label, item}); {[item], item + 1}
      end,
      fn item -> IO.inspect({:close, label, item}) end
    )
  end

  defp outer, do: Stream.map([[1, 2], [3, 4], [5, 6, 7]], fn values ->
    IO.inspect({:outer, values})
    values
  end)

  defp fail_mapper do
    stream = Stream.zip_with([source(:one, 4), source(:two, 4), source(:three, 4)], fn
      [1, 1, 1] -> :erlang.error(RuntimeError.exception("row mapper error"))
      values -> Enum.sum(values)
    end)
    Enum.to_list(stream)
  rescue
    error in RuntimeError -> IO.puts(Exception.message(error))
  end
end
