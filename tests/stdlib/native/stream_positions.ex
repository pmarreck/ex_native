defmodule StreamPositionsContract do
  # Enum.fetch/2 and find_index/2 read a stream no further than they must.
  def main do
    fetches()
    values()
    generated()
    indexes()
    empty()
    stops()
    mixed()
    cleanup()
  end

  # Positions from both ends, the last ones and those just outside.
  defp fetches do
    for position <- [0, 1, 2, 3, 9, -1, -2, -3, -4, -9] do
      IO.inspect({position, Enum.fetch(doubled(), position)})
    end
  end

  # An item may be nil or false, which is not a miss.
  defp values do
    items = Stream.map([1, 2, 3], &judge/1)
    IO.inspect({Enum.fetch(items, 0), Enum.fetch(items, 1), Enum.fetch(items, 2)})
    IO.inspect({Enum.fetch(items, -3), Enum.fetch(items, -2), Enum.fetch(items, 3)})
  end

  # Streams that the compiler reads without a helper.
  defp generated do
    IO.inspect(
      {Enum.fetch(countdown(4), 1), Enum.fetch(countdown(4), -1), Enum.fetch(countdown(4), 4)}
    )

    IO.inspect(Enum.fetch(Stream.iterate(1, &double/1), 10))
    IO.inspect(Enum.fetch(resource(:fetched, 3), -2))
  end

  defp indexes do
    IO.inspect(Enum.find_index(doubled(), fn n -> n == 6 end))
    IO.inspect(Enum.find_index(doubled(), fn n -> n == 4 end))
    IO.inspect(Enum.find_index(doubled(), fn n -> n == 5 end))
    IO.inspect(Enum.find_index(Stream.map([1, 2, 3], fn n -> n end), &judge/1))
    IO.inspect(Enum.find_index(Stream.iterate(1, &double/1), fn n -> n > 1000 end))
  end

  defp judge(1), do: nil
  defp judge(2), do: false
  defp judge(n), do: n

  defp empty do
    nothing = Stream.map([], &double/1)
    IO.inspect({Enum.fetch(nothing, 0), Enum.fetch(nothing, -1), Enum.fetch(nothing, 1)})
    IO.inspect(Enum.find_index(nothing, fn n -> n == 1 end))
    IO.inspect(Enum.find_index(countdown(0), fn n -> n == 1 end))
  end

  # The item after the wanted one would be an error.
  defp stops do
    IO.inspect(Enum.fetch(Stream.map(resource(:fetch_stops, 9), &fail_at_three/1), 1))
    IO.inspect(Enum.fetch(Stream.map(Stream.iterate(1, fn n -> n + 1 end), &fail_at_three/1), 0))

    IO.inspect(
      Enum.find_index(Stream.map(resource(:find_stops, 9), &fail_at_three/1), fn n -> n == 2 end)
    )
  end

  # Only the run decides whether the source is a stream or a list.
  defp mixed do
    for lazy <- [true, false] do
      source = if lazy, do: doubled(), else: numbers()
      IO.inspect({Enum.fetch(source, 1), Enum.fetch(source, -1), Enum.fetch(source, 7)})
      IO.inspect(Enum.find_index(source, fn n -> n < 3 end))
    end
  end

  # An error in the function closes the source, once.
  defp cleanup do
    IO.inspect(
      failure(fn ->
        Enum.find_index(resource(:find_fails, 9), fn n -> fail_at_three(n) == 0 end)
      end)
    )

    IO.inspect(
      failure(fn -> Enum.fetch(Stream.map(resource(:fetch_fails, 9), &fail_at_three/1), 5) end)
    )
  end

  defp failure(work) do
    work.()
    :none
  rescue
    ErlangError -> :failed
  end

  defp fail_at_three(3), do: :erlang.error(:touched)
  defp fail_at_three(n), do: n

  defp numbers, do: [3, 1, 2]
  defp double(n), do: n * 2
  defp doubled, do: Stream.map(numbers(), &double/1)

  defp countdown(from) do
    Stream.unfold(from, fn
      0 -> nil
      n -> {n, n - 1}
    end)
  end

  defp resource(label, count) do
    Stream.resource(
      fn -> IO.inspect({:start, label, count}) && 1 end,
      fn
        n when n > count -> {:halt, n}
        n -> {[n], n + 1}
      end,
      fn n -> IO.inspect({:close, label, n}) end
    )
  end
end
