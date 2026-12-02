defmodule StreamChunkContract do
  def main do
    IO.inspect(Enum.chunk_by([1, 3, 2, 4, 5], &rem(&1, 2)))
    IO.inspect(Enum.chunk_every([1, 2, 3, 4, 5], 2))
    IO.inspect(Enum.chunk_every([1, 2, 3, 4, 5], 3, 2))
    IO.inspect(Enum.chunk_every([1, 2, 3, 4, 5], 2, 2, :discard))
    IO.inspect(Enum.chunk_every([1, 2, 3, 4, 5], 3, 2, source(:pad, [6, 7, 8])))
    IO.inspect(Enum.chunk_while(source(:early, [1, 2, 3]), 0, &stop_on_two/2, &flush/1))

    run(Stream.chunk_by(source(:key_changes, [1, 3, 2, 4, 5]), fn item ->
      IO.inspect({:key, item})
      rem(item, 2)
    end))
    run(Stream.chunk_by([1, 1.0, 1, 1], fn value -> value end))
    run(Stream.chunk_every(source(:default, [1, 2, 3, 4, 5]), 2))
    run(Stream.chunk_every(source(:overlap, [1, 2, 3, 4, 5]), 3, 2))
    run(Stream.chunk_every(source(:gaps, [1, 2, 3, 4, 5]), 2, 3))
    run(Stream.chunk_every([], 3, 2, source(:unused, [1, 2, 3])))

    IO.puts("chunk consumer halts")
    stream = Stream.chunk_while(source(:control, [1, 2]), 0, &emit_one/2, &flush/1)
    observe(Enumerable.reduce(stream, {:cont, []}, fn chunk, acc -> {:halt, [chunk | acc]} end))

    IO.puts("initial halt still finalizes")
    observe(Enumerable.reduce(stream, {:halt, []}, &collect/2))

    IO.puts("suspend after a chunk, then halt")
    {:suspended, [], resume} = Enumerable.reduce(stream, {:cont, []}, &pause/2)
    IO.puts("paused")
    {:suspended, [], resume} = resume.({:halt, []})
    observe(resume.({:halt, []}))
  end

  defp run(stream) do
    IO.inspect({(case stream do %Stream{} -> true; _ -> false end), Enumerable.count(stream), Enumerable.slice(stream)})
    observe(Enumerable.reduce(stream, {:cont, []}, &collect/2))
  end

  defp observe({:done, acc}), do: IO.inspect({:done, acc})
  defp observe({:halted, acc}), do: IO.inspect({:halted, acc})
  defp collect(chunk, acc), do: {:cont, [chunk | acc]}
  defp pause(chunk, acc), do: (IO.inspect({:chunk, chunk}); {:suspend, acc})

  defp flush(state), do: (IO.inspect({:flush, state}); {:cont, [:last, state], state})
  defp emit_one(item, state), do: {:cont, [item], state + item}
  defp stop_on_two(2, state), do: {:halt, state}
  defp stop_on_two(item, state), do: emit_one(item, state)

  defp source(label, values) do
    Stream.resource(fn -> IO.inspect({:start, label}); values end, fn
      [] -> IO.inspect({:done, label}); {:halt, []}
      [item | rest] -> IO.inspect({:item, label, item}); {[item], rest}
    end, fn state -> IO.inspect({:cleanup, label, state}) end)
  end
end
