defmodule StreamReduceContract do
  # Enum.reduce/3 takes the items of a stream one at a time, as they come.
  def main do
    transforms()
    sources()
    empty()
    order()
    layouts()
    mixed()
    halting()
    cleanup()
    IO.inspect(numbers() |> Stream.map(&double/1) |> Enum.take(2))
  end

  defp transforms do
    IO.inspect(numbers() |> Stream.map(&double/1) |> Enum.reduce(0, &subtract/2))
    IO.inspect(numbers() |> Stream.filter(fn n -> n > 1 end) |> Enum.reduce(10, &subtract/2))

    IO.inspect(
      numbers()
      |> Stream.map(&double/1)
      |> Stream.reject(fn n -> n == 4 end)
      |> Stream.with_index()
      |> Enum.reduce(0, fn {n, index}, sum -> sum * 10 + n + index end)
    )
  end

  defp sources do
    IO.inspect(1..4 |> Stream.map(&double/1) |> Enum.reduce(1, &subtract/2))
    IO.inspect(1 |> Stream.iterate(&double/1) |> Stream.take(5) |> Enum.reduce(0, &subtract/2))
    IO.inspect(Enum.reduce(countdown(4), 0, &subtract/2))
    IO.inspect(Enum.reduce(resource(:direct, 2), 0, &subtract/2))
    # A stream may read an enumerable function that the program wrote.
    own = fn command, reducer -> Enumerable.reduce([5, 6], command, reducer) end
    IO.inspect(own |> Stream.map(&double/1) |> Enum.reduce(0, &subtract/2))
  end

  # The initial value comes back, and nothing is called.
  defp empty do
    never = fn _item, _acc -> :erlang.error(:called_for_empty) end
    IO.inspect([] |> Stream.map(&double/1) |> Enum.reduce(:initial, never))
    IO.inspect(numbers() |> Stream.filter(fn n -> n > 9 end) |> Enum.reduce(:initial, never))
    IO.inspect(Enum.reduce(countdown(0), :initial, never))
    IO.inspect(Enum.reduce(resource(:empty, 0), :initial, never))
  end

  # Each item passes all stages and the reducer before the next one starts.
  defp order do
    numbers()
    |> Stream.each(fn n -> IO.inspect({:first, n}) end)
    |> Stream.map(fn n -> IO.inspect({:second, n * 10}) end)
    |> Enum.reduce([], fn {:second, n}, acc -> IO.inspect([n | acc]) end)
    |> IO.inspect()
  end

  # The accumulator starts as an atom and becomes a tuple.
  defp layouts do
    IO.inspect(
      numbers()
      |> Stream.map(fn n -> {n, Integer.to_string(n)} end)
      |> Enum.reduce(nil, fn
        {n, text}, nil -> {n, text}
        {n, text}, {sum, joined} -> {sum + n, joined <> text}
      end)
    )
  end

  # Only the run decides whether the source is a stream or a list.
  defp mixed do
    for lazy <- [true, false] do
      source = if lazy, do: Stream.map(numbers(), &double/1), else: numbers()
      IO.inspect(Enum.reduce(source, 0, &subtract/2))
    end
  end

  # What stops Enum.reduce_while/3 is an ordinary value here.
  defp halting do
    IO.inspect(
      numbers()
      |> Stream.map(&double/1)
      |> Enum.reduce({:halt, 0}, fn n, {:halt, sum} -> {:halt, sum + n} end)
    )
  end

  # An error in the reducer closes the source, once.
  defp cleanup do
    Enum.reduce(resource(:failing, 3), 0, fn
      2, _sum -> :erlang.error(:stopped)
      n, sum -> sum + n
    end)
  rescue
    error in ErlangError -> IO.inspect(error.original)
  end

  defp numbers, do: [3, 1, 2]
  defp double(n), do: n * 2
  defp subtract(item, acc), do: item - acc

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
