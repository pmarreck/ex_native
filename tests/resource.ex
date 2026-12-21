defmodule Batch do
  def main do
    [s] = System.argv()
    n = String.to_integer(s)

    stream = Stream.resource(
      fn ->
        IO.puts("start")
        0
      end,
      fn
        0 -> {[], 1}
        1 -> {[10, 20], 2}
        2 -> {[30, 40], 3}
        3 -> {:halt, 4}
      end,
      fn state -> IO.puts("close #{state}") end
    )

    IO.puts(Enum.join(Enum.take(stream, n), ","))
  end
end
