defmodule StreamDistinctContract do
  def main do
    IO.inspect(Enum.take(Stream.uniq([1, 1.0, 1, 2, 1.0, 3]), 8))
    IO.inspect(Enum.take(Stream.uniq([]), 2))
    stream = Stream.uniq_by(source(), fn item ->
      IO.inspect({:key, item})
      rem(item, 3)
    end)
    IO.puts("constructed")
    {:suspended, [], resume} = Enumerable.reduce(stream, {:suspend, []}, &pause/2)
    IO.puts("paused before resource")
    {:suspended, [first], resume} = resume.({:cont, []})
    IO.inspect({:first, first})
    {:suspended, [second], resume} = resume.({:cont, []})
    IO.inspect({:second, second})
    {:halted, :done} = resume.({:halt, :done})
    IO.puts("halted")
  end

  defp pause(value, _acc), do: {:suspend, [value]}

  defp source do
    Stream.resource(fn -> IO.puts("start"); [1, 4, 7, 2, 5, 3] end, fn
      [] -> {:halt, []}
      [item | rest] -> IO.inspect({:item, item}); {[item], rest}
    end, fn state -> IO.inspect({:cleanup, state}) end)
  end
end
