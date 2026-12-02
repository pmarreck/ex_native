defmodule NativeStdlibStream do
  def main do
    StreamInitialControlOracle.main()
    NativeStreamConstructorReduction.main()
    StreamLazyPipelineFixture.main()
    StreamEnumTakeBoundaries.main()
    StreamCleanupErrorOracle.main()
  end
end

defmodule StreamInitialControlOracle do
  defp stream do
    Stream.resource(
      fn -> IO.puts("start"); 0 end,
      fn
        0 -> IO.puts("yield 0"); {[10, 11], 1}
        1 -> IO.puts("halt 1"); {:halt, 1}
      end,
      fn state -> IO.inspect({:cleanup, state}) end
    )
  end

  defp reducer do
    fn item, _acc ->
      IO.inspect({:reducer, item})
      {:suspend, item}
    end
  end

  def main do
    IO.puts("direct halt")
    {:halted, initial} = Enumerable.reduce(stream(), {:halt, 3}, reducer())
    IO.inspect({:halted, initial})

    IO.puts("initial suspend, halt on resume")
    {:suspended, 3, resume} = Enumerable.reduce(stream(), {:suspend, 3}, reducer())
    IO.puts("resume")
    {:halted, initial} = resume.({:halt, 4})
    IO.inspect({:halted, initial})

    IO.puts("initial suspend, then resume twice")
    {:suspended, 3, resume} = Enumerable.reduce(stream(), {:suspend, 3}, reducer())
    IO.puts("resume")
    {:suspended, first, resume} = resume.({:cont, 4})
    IO.inspect({:suspended, first})
    {:suspended, second, resume} = resume.({:cont, 5})
    IO.inspect({:suspended, second})
    {:halted, initial} = resume.({:cont, 6})
    IO.inspect({:halted, initial})
  end
end

defmodule NativeStreamConstructorReduction do
  def main do
    iterate()
    unfold()
  end

  defp iterate do
    source = Stream.iterate(2, fn current ->
      IO.inspect({:advance, current})
      current * 2
    end)
    IO.inspect(Enumerable.count(source))
    reducer = fn item, acc ->
      IO.inspect({:item, item})
      {:suspend, acc + item}
    end

    {:suspended, 0, resume} = Enumerable.reduce(source, {:suspend, 0}, reducer)
    IO.puts("resume")
    {:suspended, first, resume} = resume.({:cont, 0})
    IO.inspect({:first, first})
    {:suspended, second, resume} = resume.({:cont, first})
    IO.inspect({:second, second})
    {:halted, sum} = resume.({:halt, second})
    IO.inspect({:halted, sum})
  end

  defp unfold do
    source = Stream.unfold(1, fn current ->
      IO.inspect({:next, current})
      if current < 4, do: {current, current + 1}, else: nil
    end)
    reducer = fn item, acc ->
      IO.inspect({:item, item})
      command = if item == 1, do: :suspend, else: :cont
      {command, item + acc}
    end

    {:suspended, first, resume} = Enumerable.reduce(source, {:cont, 0}, reducer)
    IO.inspect({:suspended, first})
    {:done, sum} = resume.({:cont, first})
    IO.inspect({:done, sum})
  end
end

defmodule StreamLazyPipelineFixture do
  alias Stream, as: StreamSource
  alias Enumerable, as: Reduce

  def main do
    stream = StreamSource.iterate(1, fn i ->
      IO.inspect({:next, i})
      i + 1
    end)
    |> StreamSource.map(fn i ->
      IO.inspect({:map, i})
      i * 3 + 1
    end)
    |> StreamSource.filter(fn result ->
      IO.inspect({:filter, result})
      rem(result, 5) == 0
    end)

    IO.puts("constructed")
    IO.inspect({is_struct(stream, Stream), Reduce.count(stream), Reduce.member?(stream, 5), Reduce.slice(stream)})
    {:halted, {0, checksum}} = Reduce.reduce(stream, {:cont, {2, 0}}, fn value, {remaining, checksum} ->
      IO.inspect({:yield, value})
      command = if remaining == 1, do: :halt, else: :cont
      {command, {remaining - 1, checksum * 33 + value}}
    end)
    IO.inspect(checksum)
  end
end

defmodule StreamEnumTakeBoundaries do
  def main do
    IO.inspect(take(0))
    IO.inspect(take(2))
    IO.inspect(take(20))
    IO.inspect(take(-2))
    IO.inspect(take(-20))
  end

  defp take(amount) do
    IO.inspect({:take, amount})

    Stream.resource(
      fn -> IO.puts("start"); 1 end,
      fn state ->
        IO.inspect({:next, state})
        if state > 4, do: {:halt, state}, else: {[state, state + 1], state + 2}
      end,
      &IO.inspect({:cleanup, &1})
    )
    |> Stream.map(fn item -> IO.inspect({:map, item}); item * 3 end)
    |> Stream.filter(fn item -> IO.inspect({:filter, item}); rem(item, 2) == 0 end)
    |> Enum.take(amount)
  end
end

defmodule StreamCleanupErrorOracle do
  def main do
    for failure <- [:start, :producer, :consumer, :cleanup] do
      IO.inspect(failure)
      stream = Stream.resource(
        fn ->
          IO.puts("start")
          if failure == :start, do: raise(ArgumentError, "start failed"), else: 0
        end,
        fn
          0 ->
            IO.puts("producer 0")
            if failure == :producer, do: raise(ArgumentError, "producer failed"), else: {[10, 11], 1}
          1 ->
            IO.puts("producer 1")
            {:halt, 1}
        end,
        fn state ->
          IO.inspect({:cleanup, state})
          if failure == :cleanup, do: raise(ArgumentError, "cleanup failed"), else: :ok
        end
      )

      try do
        Enumerable.reduce(stream, {:cont, 0}, fn item, acc ->
          IO.inspect({:consumer, item})
          if failure == :consumer, do: raise(ArgumentError, "consumer failed"), else: {:cont, item + acc}
        end)
      rescue
        error in ArgumentError -> IO.puts(Exception.message(error))
      end
    end
  end
end

defmodule StreamResourceTransfers do
  def main do
    for reason <- [:throw, :exit, :override] do
      stream = Stream.resource(
        fn -> :initial end,
        fn _ ->
          if reason == :throw, do: throw(:producer), else: {[1, 2], :advanced}
        end,
        fn state ->
          IO.inspect({:cleanup, state})
          if reason == :override, do: raise(ArgumentError, "cleanup overrides original")
        end
      )

      try do
        Enumerable.reduce(stream, {:cont, 0}, fn value, acc ->
          IO.inspect({:reducer, value})
          if reason == :exit do
            exit(:consumer)
          else
            if reason == :override, do: throw(:consumer), else: {:cont, value + acc}
          end
        end)
      rescue
        error in ArgumentError -> IO.puts(Exception.message(error))
      catch
        :throw, value -> IO.inspect({:throw, value})
        :exit, value -> IO.inspect({:exit, value})
      end
    end
  end
end
