defmodule StreamJoinsContract do
  defmodule Loud do
    defstruct [:name]

    defimpl String.Chars do
      def to_string(loud), do: IO.inspect("text of " <> loud.name) && loud.name
    end
  end

  # Enum.join/1, join/2 and map_join/3 take the items of a stream one at a
  # time, and each becomes text before the next one is read.
  def main do
    joins()
    map_joins()
    empty()
    order()
    mixed()
    cleanup()
  end

  defp joins do
    IO.inspect(doubled() |> Enum.join())
    IO.inspect(doubled() |> Enum.join(", "))
    IO.inspect(Stream.map(["a", "b"], fn text -> text end) |> Enum.join("-"))
    IO.inspect(Stream.map([1, 2], fn n -> if n == 1, do: :one, else: "two" end) |> Enum.join("|"))
    IO.inspect(Stream.map([1, 2], fn n -> n / 2 end) |> Enum.join(" "))
    IO.inspect(Enum.join(countdown(3), "é"))
    IO.inspect(Enum.join(resource(:joined, 2), ","))
  end

  defp map_joins do
    IO.inspect(doubled() |> Enum.map_join(", ", fn n -> n + 1 end))
    IO.inspect(doubled() |> Enum.map_join(fn n -> "<" <> Integer.to_string(n) <> ">" end))
    IO.inspect(countdown(3) |> Enum.map_join("/", fn n -> if n > 1, do: n, else: :end end))
    IO.inspect(doubled() |> Enum.map(fn n -> n + 1 end) |> Enum.join("+"))
  end

  defp empty do
    IO.inspect(Stream.map([], &double/1) |> Enum.join())
    IO.inspect(Enum.join(countdown(0), ","))
    IO.inspect(Enum.map_join(countdown(0), ",", &never/1))
  end

  defp order do
    named = fn -> Stream.map(["a", "b"], fn name -> %Loud{name: IO.inspect(name)} end) end
    IO.inspect(Enum.join(named.(), ","))
    IO.inspect(Enum.map_join(named.(), ",", fn loud -> %Loud{name: loud.name <> "!"} end))
  end

  # Only the run decides whether the source is a stream or a list.
  defp mixed do
    for lazy <- [true, false] do
      source = if lazy, do: doubled(), else: numbers()

      IO.inspect(
        {Enum.join(source), Enum.join(source, ","), Enum.map_join(source, ";", &double/1)}
      )
    end
  end

  # An error in the function closes the source, once.
  defp cleanup do
    IO.inspect(failure(fn -> Enum.map_join(resource(:fails, 3), ",", &fail_at_two/1) end))
  end

  defp failure(work) do
    work.()
    "none"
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
