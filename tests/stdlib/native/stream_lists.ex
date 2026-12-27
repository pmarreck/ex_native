defmodule StreamListsContract do
  # The functions of Enum that build lists take the items of a stream one at
  # a time.
  def main do
    filters()
    flat_maps()
    distinct()
    reverses()
    empty()
    order()
    mixed()
    cleanup()
  end

  # Only false and nil leave an item out.
  defp filters do
    IO.inspect(doubled() |> Enum.filter(fn n -> n > 3 end))
    IO.inspect(doubled() |> Enum.filter(&judge/1))
    IO.inspect(doubled() |> Enum.split_with(fn n -> n > 3 end))
    IO.inspect(doubled() |> Enum.split_with(&judge/1))
    IO.inspect(Enum.filter(countdown(5), fn n -> rem(n, 2) == 1 end))
    IO.inspect(Enum.split_with(countdown(5), fn n -> rem(n, 2) == 1 end))
    IO.inspect(Enum.filter(resource(:none, 4), fn n -> IO.inspect(n) > 9 end))
    IO.inspect(Enum.filter(countdown(10_000), fn n -> n < 3 end))
  end

  defp judge(2), do: nil
  defp judge(4), do: false
  defp judge(n), do: n

  # The inner values may be of any kind.
  defp flat_maps do
    IO.inspect(doubled() |> Enum.flat_map(fn n -> [n, {n}] end))
    IO.inspect(doubled() |> Enum.flat_map(fn n -> if n == 2, do: [], else: [n] end))
    IO.inspect(doubled() |> Enum.flat_map(fn n -> 1..n//1 end))
    IO.inspect(countdown(2) |> Enum.flat_map(fn n -> Stream.map([n, n], &double/1) end))
    IO.inspect(countdown(2) |> Enum.flat_map(fn n -> resource({:inner, n}, n) end))
  end

  defp distinct do
    repeated = [1, 1, 1.0, 2, 1, 1, 2, 2]
    IO.inspect(repeated |> Stream.map(fn n -> n end) |> Enum.dedup())
    IO.inspect(repeated |> Stream.map(fn n -> n end) |> Enum.uniq())
    IO.inspect([nil, nil, :a] |> Stream.map(fn item -> item end) |> Enum.dedup())
    IO.inspect(countdown(4) |> Stream.map(fn n -> div(n, 2) end) |> Enum.dedup())
    IO.inspect(countdown(4) |> Stream.map(fn n -> rem(n, 2) end) |> Enum.uniq())
  end

  defp reverses do
    IO.inspect(doubled() |> Enum.reverse())
    IO.inspect(Enum.reverse(countdown(3)))
    IO.inspect(Enum.reverse(resource(:reversed, 3)))
  end

  defp empty do
    nothing = Stream.map([], &double/1)
    IO.inspect(Enum.filter(nothing, &never/1))
    IO.inspect(Enum.split_with(nothing, &never/1))
    IO.inspect(Enum.flat_map(countdown(0), &never/1))
    IO.inspect(Enum.dedup(nothing))
    IO.inspect(Enum.uniq(countdown(0)))
    IO.inspect(Enum.reverse(nothing))
  end

  # Each item passes all stages and the function before the next one starts.
  defp order do
    staged = fn -> Stream.map(numbers(), fn n -> IO.inspect({:stage, n}) end) end
    IO.inspect(Enum.filter(staged.(), fn {:stage, n} -> IO.inspect(n) > 1 end))
    IO.inspect(Enum.split_with(staged.(), fn {:stage, n} -> IO.inspect(n) > 1 end))
    IO.inspect(Enum.flat_map(staged.(), fn {:stage, n} -> [IO.inspect(n)] end))
  end

  # Only the run decides whether the source is a stream or a list.
  defp mixed do
    for lazy <- [true, false] do
      source = if lazy, do: doubled(), else: numbers()
      IO.inspect(Enum.filter(source, fn n -> n > 2 end))
      IO.inspect(Enum.split_with(source, fn n -> n > 2 end))
      IO.inspect(Enum.flat_map(source, fn n -> [n, n] end))
      IO.inspect({Enum.dedup(source), Enum.uniq(source), Enum.reverse(source)})
    end
  end

  # An error in the function closes the source, once.
  defp cleanup do
    IO.inspect(failure(fn -> Enum.filter(resource(:filter, 3), &fail_at_two/1) end))
    IO.inspect(failure(fn -> Enum.split_with(resource(:split, 3), &fail_at_two/1) end))
    IO.inspect(failure(fn -> Enum.flat_map(resource(:flat, 3), fn n -> [fail_at_two(n)] end) end))
  end

  defp failure(work) do
    work.()
    :none
  rescue
    error in ErlangError -> error.original
  end

  defp fail_at_two(2), do: :erlang.error(:stopped)
  defp fail_at_two(n), do: n

  defp never(_item), do: :erlang.error(:called_for_empty)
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
