defmodule NativeActorCollector do
  defstruct [:total]

  def pause(value) do
    receive do
    after
      1 -> value
    end
  end
end

defimpl Collectable, for: NativeActorCollector do
  def into(%NativeActorCollector{total: total}) do
    collector = fn
      acc, {:cont, item} -> NativeActorCollector.pause(acc + item)
      acc, :done -> acc
      _acc, :halt -> :ok
    end

    {total, collector}
  end
end

defmodule NativeActorWait do
  def main do
    case System.argv() do
      ["self", count] -> IO.puts(repeat(String.to_integer(count)))
      ["mutual", count] -> IO.puts(first(String.to_integer(count)))
      ["sum", count] -> IO.puts(sum(String.to_integer(count)))
      ["resource"] -> IO.puts(resource())
      ["collector"] -> IO.puts(collect())
      ["raised"] -> IO.puts(raised_after())
      ["native-error", value] -> IO.puts(wait(delay(value)))
      ["forever"] -> IO.puts(wait(:infinity))
      [value] -> protected_wait(delay(value))
      _ -> IO.puts(wait(0))
    end
  end

  defp delay("bad-atom"), do: :unknown
  defp delay("bad-binary"), do: "0"
  defp delay("huge"), do: 1329227995784915872903807060280344576
  defp delay(decimal), do: String.to_integer(decimal)

  defp protected_wait(value) do
    try do
      IO.puts(wait(value))
    rescue
      ErlangError -> IO.puts("bad timeout")
    after
      IO.puts("cleanup")
    end
  end

  defp wait(value) do
    receive do
    after
      (duration = trace(value)) -> if is_integer(duration), do: "elapsed", else: "unexpected"
    end
  end

  defp trace(value) do
    IO.puts("timeout")
    value
  end

  defp repeat(0), do: :repeated
  defp repeat(n) do
    receive do
    after
      0 -> repeat(n - 1)
    end
  end

  defp first(0), do: :first
  defp first(n) do
    receive do
    after
      0 -> second(n - 1)
    end
  end

  defp second(0), do: :second
  defp second(n), do: first(n - 1)

  defp sum(0), do: 0
  defp sum(n) do
    receive do
    after
      0 -> sum(n - 1) + n
    end
  end

  defp resource do
    stream =
      Stream.resource(
        fn -> 0 end,
        fn state ->
          NativeActorCollector.pause(
            if state == 3, do: {:halt, state}, else: {[state], state + 1}
          )
        end,
        fn state -> IO.puts(NativeActorCollector.pause(state)) end
      )

    Enum.join(Enum.take(stream, 2), ",")
  end

  defp collect do
    for number <- [1, 2], into: %NativeActorCollector{total: 10} do
      NativeActorCollector.pause(number)
    end
  end

  defp raised_after do
    try do
      receive do
      after
        0 -> raise "after raised"
      end
    rescue
      RuntimeError -> :rescued
    end
  end
end
