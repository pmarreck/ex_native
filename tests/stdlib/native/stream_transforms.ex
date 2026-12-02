defmodule StreamTransformsContract do
  def main do
    IO.puts("drop forward")
    stream = Stream.drop(source(), 2)
    IO.puts("constructed")
    halt_on_item(stream)

    IO.puts("drop backward")
    halt_on_item(Stream.drop(source(), -2))

    IO.puts("drop backward short")
    observe(Enumerable.reduce(Stream.drop(source(), -6), {:cont, []}, &collect/2))

    IO.puts("drop zero")
    pause_before_item(Stream.drop(source(), 0))

    IO.puts("drop suspended")
    pause_before_item(Stream.drop(source(), -2))

    IO.puts("drop initial halt")
    observe(Enumerable.reduce(Stream.drop(source(), 2), {:halt, []}, &collect/2))

    IO.puts("drop while")
    stream = Stream.drop_while(source(), fn item ->
      IO.inspect({:check, item})
      item < 2
    end)

    observe(Enumerable.reduce(stream, {:cont, []}, &collect/2))

    IO.puts("take backward suspended")
    pause_before_item(Stream.take(source(), -2))

    IO.puts("take backward initial halt")
    observe(Enumerable.reduce(Stream.take(source(), -2), {:halt, []}, &collect/2))

    IO.puts("index default")
    observe(Enumerable.reduce(Stream.with_index(source()), {:cont, []}, &collect/2))

    IO.puts("index offset")
    pause_before_item(Stream.with_index(source(), -2))

    IO.puts("index mapper")
    halt_on_item(Stream.with_index(source(), fn item, index ->
      IO.inspect({:mapper, item, index})
      item * 10 - index
    end))

    IO.puts("take zero")
    observe(Enumerable.reduce(Stream.take(source(), 0), {:cont, []}, &collect/2))

    IO.puts("take last suspension")
    observe(Enumerable.reduce(Stream.take(source(), 1), {:cont, []}, fn item, acc ->
      IO.inspect({:item, item})
      {:suspend, [item | acc]}
    end))

    IO.puts("reject")
    halt_on_item(Stream.reject(source(), fn item ->
      IO.inspect({:check, item})
      item < 2
    end))

    IO.puts("take while")
    observe(Enumerable.reduce(Stream.take_while(source(), fn item ->
      IO.inspect({:check, item})
      item < 2
    end), {:cont, []}, &collect/2))

    protocol(Stream.drop(source(), -1))
    protocol(Stream.with_index(source()))
    protocol(Stream.take(source(), 2))
    protocol(Stream.take(source(), -2))

    [signed_count] = System.argv()
    protocol(Stream.take(source(), String.to_integer(signed_count)))
  end

  defp source do
    Stream.resource(
      fn -> IO.puts("start"); 0 end,
      fn
        5 -> IO.puts("done"); {:halt, 5}
        state -> IO.inspect({:next, state}); {[state], state + 1}
      end,
      fn state -> IO.inspect({:cleanup, state}) end
    )
  end

  defp halt_on_item(stream) do
    observe(Enumerable.reduce(stream, {:cont, []}, fn item, acc ->
      IO.inspect({:item, item})
      {:halt, [item | acc]}
    end))
  end

  defp pause_before_item(stream) do
    {:suspended, [], resume} =
      Enumerable.reduce(stream, {:suspend, []}, fn item, acc ->
        IO.inspect({:item, item})
        {:suspend, [item | acc]}
      end)

    IO.puts("paused")
    {:suspended, [item], resume} = resume.({:cont, []})
    IO.inspect({:resume, item})
    observe(resume.({:halt, [item]}))
  end

  defp collect(item, acc), do: {:cont, [item | acc]}

  defp protocol(stream) do
    IO.inspect({(case stream do %Stream{} -> true; _ -> false end), is_function(stream, 2)})
    IO.inspect({Enumerable.count(stream), Enumerable.member?(stream, 0), Enumerable.slice(stream)})
  end

  defp observe({:done, value}), do: IO.inspect({:done, value})
  defp observe({:halted, value}), do: IO.inspect({:halted, value})
  defp observe({:suspended, value, _continue}), do: IO.inspect({:unexpected_suspension, value})
end
