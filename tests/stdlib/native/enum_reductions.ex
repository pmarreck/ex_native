defmodule EnumReductionsContract do
  def main do
    IO.inspect(Enum.reduce([3, 2, 1], &subtract/2))
    IO.inspect(Enum.reduce([:one], fn _item, _acc -> :erlang.error(:called_for_singleton) end))
    IO.inspect(Enum.reduce(resource(:reduce), &subtract/2))
    report_empty()

    IO.inspect(Enum.flat_map_reduce([1, 2, 3], 0, fn item, acc ->
      {[[item]], item + acc}
    end))

    IO.inspect(Enum.flat_map_reduce(resource(:outer), 0, fn item, acc ->
      IO.inspect({:map, item, acc})
      case item do
        3 -> {:halt, acc}
        _ -> {resource({:inner, item}), acc + item}
      end
    end))

    IO.inspect(Enum.flat_map_reduce([], :initial, fn item, acc -> {[item], acc} end))
  end

  defp subtract(item, acc) do
    IO.inspect({:subtract, item, acc})
    item - acc
  end

  defp report_empty do
    Enum.reduce([], &subtract/2)
  rescue
    error in Enum.EmptyError -> IO.puts(Exception.message(error))
  end

  defp resource(label) do
    Stream.resource(
      fn -> IO.inspect({:start, label}); 1 end,
      fn
        5 -> {:halt, 5}
        index -> IO.inspect({:read, label, index}); {[index], index + 1}
      end,
      fn state -> IO.inspect({:close, label, state}) end
    )
  end
end
