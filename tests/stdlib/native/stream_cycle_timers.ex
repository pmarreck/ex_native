defmodule CycleTimersContract do
  def main do
    IO.inspect(Enum.take(Stream.cycle([1, 2, 3]), 8))
    IO.inspect(Enum.take(Stream.cycle(Range.new(7, 8)), 5))
    IO.inspect(Enum.take(Stream.cycle(source(:normal, 2)), 5))
    initial_halt()
    empty_list()
    empty_source()
    changing_source()

    interval = Stream.interval(0)
    timer = Stream.timer(0)
    timer_is_struct = case timer do
      %Stream{} -> true
      _ -> false
    end
    IO.inspect({is_function(interval, 2), timer_is_struct})
    IO.inspect(Enum.take(Stream.interval(0), 4))
    IO.inspect(Enum.to_list(Stream.timer(0)))
    {:suspended, [], resume} = Enumerable.reduce(Stream.timer(:infinity), {:suspend, []}, &collect/2)
    {:halted, []} = resume.({:halt, []})
    IO.puts("halted without waiting")
    IO.inspect(Enum.take(Stream.interval(:infinity), 0))
  end

  defp initial_halt do
    {:halted, []} = Enumerable.reduce(Stream.cycle(source(:halt, 2)), {:halt, []}, &collect/2)
    IO.puts("cycle halted")
  end

  defp empty_list do
    Stream.cycle([])
    IO.puts("empty list was accepted")
  rescue
    error in ArgumentError -> IO.puts(Exception.message(error))
  end

  defp empty_source do
    stream = Stream.cycle(source(:empty, 0))
    IO.puts("empty source constructed")
    Enum.take(stream, 1)
  rescue
    error in ArgumentError -> IO.puts(Exception.message(error))
  end

  defp changing_source do
    Process.put(:cycle_pass, 0)
    stream = Stream.resource(
      fn ->
        pass = Process.get(:cycle_pass, 0)
        Process.put(:cycle_pass, pass + 1)
        IO.inspect({:pass, pass})
        pass
      end,
      fn
        0 -> {[7], 1}
        1 -> {:halt, 1}
      end,
      fn pass -> IO.inspect({:end_pass, pass}) end
    )
    Enum.take(Stream.cycle(stream), 2)
  rescue
    error in RuntimeError -> IO.puts(Exception.message(error))
  end

  defp source(label, size) do
    Stream.resource(
      fn -> IO.inspect({:start, label}); 0 end,
      fn
        index when index == size -> {:halt, index}
        index -> IO.inspect({:read, label, index}); {[index], index + 1}
      end,
      fn index -> IO.inspect({:close, label, index}) end
    )
  end

  defp collect(item, acc), do: {:cont, [item | acc]}
end
