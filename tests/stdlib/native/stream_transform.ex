defmodule StreamTransformOracle do
  def main do
    IO.puts("initial halt")
    show(Enumerable.reduce(transform(:normal), {:halt, []}, &collect/2))
    IO.puts("initial pause and halt")
    {:suspended, [], resume} = Enumerable.reduce(transform(:normal), {:suspend, []}, &collect/2)
    IO.puts("paused")
    show(resume.({:halt, []}))
    IO.puts("natural completion")
    show(Enumerable.reduce(transform(:normal), {:cont, []}, &collect/2))
    IO.puts("transform stops")
    show(Enumerable.reduce(transform(:stop), {:cont, []}, &collect/2))
    IO.puts("consumer stops")
    show(Enumerable.reduce(transform(:normal), {:cont, []}, fn item, acc ->
      IO.inspect({:output, item})
      {:halt, [item | acc]}
    end))
    IO.puts("pause in child then stop")
    {:suspended, [item], resume} = Enumerable.reduce(transform(:normal), {:cont, []}, fn item, acc ->
      IO.inspect({:output, item})
      {:suspend, [item | acc]}
    end)
    IO.puts("paused")
    show(resume.({:halt, [item]}))
    IO.puts("pause in child then resume")
    {:suspended, [item], resume} = Enumerable.reduce(transform(:normal), {:cont, []}, fn item, acc ->
      IO.inspect({:output, item})
      {:suspend, [item | acc]}
    end)
    {:suspended, [next], resume} = resume.({:cont, []})
    show(resume.({:halt, [item, next]}))
    IO.puts("step raises")
    try do
      Enum.to_list(transform(:raise))
    rescue
      error in RuntimeError -> IO.puts(Exception.message(error))
    end
  end

  defp transform(mode) do
    stream = Stream.transform(source(:outer, [1, 2]),
      fn -> IO.puts("start transform"); 0 end,
      fn item, acc ->
        IO.inspect({:step, item, acc})
        case {mode, item} do
          {:stop, 2} -> {:halt, acc}
          {:raise, 2} -> :erlang.error(RuntimeError.exception("step error"))
          _ -> {source(:inner, [item * 10, item * 10 + 1]), acc + item}
        end
      end,
      fn acc -> IO.inspect({:last, acc}); {source(:last, [100]), acc + 10} end,
      fn state -> IO.inspect({:close_transform, state}) end)
    IO.inspect({:created, (case stream do %Stream{} -> true; _ -> false end), is_function(stream, 2)})
    stream
  end

  defp source(label, values) do
    Stream.resource(fn -> IO.inspect({:start, label}); values end, fn
      [] -> IO.inspect({:end, label}); {:halt, []}
      [item | rest] -> IO.inspect({:emit, label, item}); {[item], rest}
    end, fn state -> IO.inspect({:close, label, state}) end)
  end

  defp collect(item, acc) do
    IO.inspect({:output, item})
    {:cont, [item | acc]}
  end

  defp show({:halted, result}), do: IO.inspect({:halted, result})
  defp show({:done, result}), do: IO.inspect({:done, result})
end
