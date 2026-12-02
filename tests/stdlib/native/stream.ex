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
      case current < 4 do
        true -> {current, current + 1}
        false -> nil
      end
    end)
    reducer = fn item, acc ->
      IO.inspect({:item, item})
      command = case item do
        1 -> :suspend
        _ -> :cont
      end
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
    source = StreamSource.iterate(1, fn i ->
      IO.inspect({:next, i})
      i + 1
    end)
    mapped = StreamSource.map(source, fn i ->
      IO.inspect({:map, i})
      i * 3 + 1
    end)
    stream = StreamSource.filter(mapped, fn result ->
      IO.inspect({:filter, result})
      rem(result, 5) == 0
    end)

    IO.puts("constructed")
    IO.inspect({(case stream do %Stream{} -> true; _ -> false end), Reduce.count(stream), Reduce.member?(stream, 5), Reduce.slice(stream)})
    {:halted, {0, checksum}} = Reduce.reduce(stream, {:cont, {2, 0}}, fn value, {remaining, checksum} ->
      IO.inspect({:yield, value})
      command = case remaining do
        1 -> :halt
        _ -> :cont
      end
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

    source = Stream.resource(
      fn -> IO.puts("start"); 1 end,
      fn state ->
        IO.inspect({:next, state})
        case state > 4 do
          true -> {:halt, state}
          false -> {[state, state + 1], state + 2}
        end
      end,
      &IO.inspect({:cleanup, &1})
    )
    mapped = Stream.map(source, fn item -> IO.inspect({:map, item}); item * 3 end)
    filtered = Stream.filter(mapped, fn item -> IO.inspect({:filter, item}); rem(item, 2) == 0 end)
    Enum.take(filtered, amount)
  end
end

defmodule StreamCleanupErrorOracle do
  def main do
    for failure <- [:start, :producer, :consumer, :cleanup] do
      IO.inspect(failure)
      stream = Stream.resource(
        fn ->
          IO.puts("start")
          case failure do
            :start -> :erlang.error(ArgumentError.exception("start failed"))
            _ -> 0
          end
        end,
        fn
          0 ->
            IO.puts("producer 0")
            case failure do
              :producer -> :erlang.error(ArgumentError.exception("producer failed"))
              _ -> {[10, 11], 1}
            end
          1 ->
            IO.puts("producer 1")
            {:halt, 1}
        end,
        fn state ->
          IO.inspect({:cleanup, state})
          case failure do
            :cleanup -> :erlang.error(ArgumentError.exception("cleanup failed"))
            _ -> :ok
          end
        end
      )

      try do
        Enumerable.reduce(stream, {:cont, 0}, fn item, acc ->
          IO.inspect({:consumer, item})
          case failure do
            :consumer -> :erlang.error(ArgumentError.exception("consumer failed"))
            _ -> {:cont, item + acc}
          end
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
          case reason do
            :throw -> throw(:producer)
            _ -> {[1, 2], :advanced}
          end
        end,
        fn state ->
          IO.inspect({:cleanup, state})
          case reason do
            :override -> :erlang.error(ArgumentError.exception("cleanup overrides original"))
            _ -> nil
          end
        end
      )

      try do
        Enumerable.reduce(stream, {:cont, 0}, fn value, acc ->
          IO.inspect({:reducer, value})
          case reason do
            :exit -> exit(:consumer)
            :override -> throw(:consumer)
            _ -> {:cont, value + acc}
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
