defmodule StreamSourcesContract do
  def main do
    IO.puts("duplicate zero")
    command(Stream.duplicate(:x, 0))
    IO.puts("duplicate three")
    command(Stream.duplicate(:x, 3))
    IO.inspect(Enum.take(Stream.duplicate([:a, :b], 3), 6))

    IO.puts("default index")
    command(Stream.from_index())
    IO.puts("offset index")
    command(Stream.from_index(-3))
    IO.puts("function index")
    command(Stream.from_index(fn index ->
      IO.inspect({:index, index})
      10 * index
    end))
    IO.inspect(Enum.take(Stream.from_index(9_223_372_036_854_775_807), 3))

    IO.puts("repeated generator")
    command(Stream.repeatedly(fn -> IO.puts("called"); :generated end))
    IO.puts("run resource")
    IO.inspect(Stream.run(Stream.resource(
      fn -> IO.puts("start"); 0 end,
      fn
        3 -> IO.puts("complete"); {:halt, 3}
        state -> IO.inspect({:emit, state}); {[state], state + 1}
      end,
      fn state -> IO.inspect({:closed, state}) end
    )))
  end

  defp command(stream) do
    structured = case stream do
      %Stream{} -> true
      _ -> false
    end
    IO.inspect({structured, is_function(stream, 2)})
    IO.inspect({Enumerable.count(stream), Enumerable.member?(stream, 1), Enumerable.slice(stream)})
    {:suspended, [], resume} = Enumerable.reduce(stream, {:suspend, []}, fn item, acc -> {:suspend, [item | acc]} end)
    IO.puts("initially suspended")
    observe(resume.({:cont, []}))
  end

  defp observe({:suspended, acc, resume}) do
    IO.inspect({:one_item, acc})
    {:halted, acc} = resume.({:halt, acc})
    IO.inspect({:halted, acc})
  end

  defp observe({:halted, acc}), do: IO.inspect({:halted, acc})
  defp observe({:done, acc}), do: IO.inspect({:done, acc})
end
