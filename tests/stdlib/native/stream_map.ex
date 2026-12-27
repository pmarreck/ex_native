defmodule StreamMapContract do
  # Enum.map/2, each/2 and sum/1, and Map.new/2, take the items of a stream one at a time.
  def main do
    maps()
    eachs()
    sums()
    new_maps()
    order()
    mixed()
    cleanup()
  end

  defp maps do
    IO.inspect(numbers() |> Stream.map(&double/1) |> Enum.map(&double/1))
    IO.inspect(numbers() |> Stream.filter(fn n -> n > 1 end) |> Enum.map(&Integer.to_string/1))
    IO.inspect(1 |> Stream.iterate(&double/1) |> Stream.take(5) |> Enum.map(fn n -> {n, n} end))
    IO.inspect(Enum.map(countdown(3), &double/1))
    IO.inspect(Enum.map(resource(:mapped, 2), &double/1))
    IO.puts(numbers() |> Stream.map(&double/1) |> Enum.map(&Integer.to_string/1) |> Enum.join())
    IO.puts(numbers() |> Stream.map(&double/1) |> Enum.map(fn n -> n + 1 end) |> Enum.join("-"))
    IO.inspect([] |> Stream.map(&double/1) |> Enum.map(&never/1))
    IO.inspect(Enum.map(countdown(0), &never/1))
  end

  # The result is :ok, whatever the function returns.
  defp eachs do
    IO.inspect(numbers() |> Stream.map(&double/1) |> Enum.each(&IO.inspect/1))
    IO.inspect(Enum.each(countdown(2), fn n -> if n == 1, do: {:halt, n}, else: false end))
    IO.inspect(Enum.each(resource(:each, 2), fn n -> IO.inspect({:item, n}) end))
    IO.inspect([] |> Stream.map(&double/1) |> Enum.each(&never/1))
  end

  defp sums do
    IO.inspect(numbers() |> Stream.map(&double/1) |> Enum.sum())
    IO.inspect(numbers() |> Stream.map(fn n -> n / 2 end) |> Enum.sum())
    IO.inspect(numbers() |> Stream.map(fn n -> if n == 1, do: 0.25, else: n end) |> Enum.sum())
    IO.inspect(numbers() |> Stream.map(fn n -> n * 9_000_000_000_000_000_000 end) |> Enum.sum())
    IO.inspect(Enum.sum(countdown(4)))
    IO.inspect(Enum.sum(resource(:sum, 3)))
    IO.inspect([] |> Stream.map(&double/1) |> Enum.sum())
    IO.inspect(Enum.sum(countdown(0)))
  end

  # Map.new/2: a later key replaces an earlier one.
  defp new_maps do
    squares = numbers() |> Stream.map(&double/1) |> Map.new(fn n -> {n, n * n} end)
    IO.inspect({squares[2], squares[4], squares[6], map_size(squares)})
    IO.inspect(Map.new(countdown(4), fn n -> {rem(n, 2), n} end)[0])
    IO.inspect(Map.new(resource(:new, 2), fn n -> IO.inspect({n, :kept}) end)[1])
    IO.inspect(Map.new(countdown(0), fn n -> {IO.inspect(n), n} end))
  end

  # Each item passes all stages and the function before the next one starts.
  defp order do
    staged = fn ->
      numbers()
      |> Stream.each(fn n -> IO.inspect({:first, n}) end)
      |> Stream.map(fn n -> IO.inspect({:second, n * 10}) end)
    end

    IO.inspect(Enum.map(staged.(), fn {:second, n} -> IO.inspect(n) + 1 end))
    IO.inspect(Enum.each(staged.(), fn {:second, n} -> IO.inspect(n) end))
    IO.inspect(staged.() |> Stream.map(fn {:second, n} -> IO.inspect(n) end) |> Enum.sum())
  end

  # Only the run decides whether the source is a stream or a list.
  defp mixed do
    for lazy <- [true, false] do
      source = if lazy, do: Stream.map(numbers(), &double/1), else: numbers()
      IO.inspect(Enum.map(source, &double/1))
      IO.inspect(Enum.each(source, &IO.inspect/1))
      IO.inspect(Enum.sum(source))
    end
  end

  # An error in the function closes the source, once.
  defp cleanup do
    IO.inspect(failure(fn -> Enum.map(resource(:map_fails, 3), &fail_at_two/1) end))
    IO.inspect(failure(fn -> Enum.each(resource(:each_fails, 3), &fail_at_two/1) end))
    IO.inspect(failure(fn -> Map.new(resource(:new_fails, 3), &{fail_at_two(&1), 1}) end))

    IO.inspect(
      failure(fn -> resource(:sum_fails, 3) |> Stream.map(&fail_at_two/1) |> Enum.sum() end)
    )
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
