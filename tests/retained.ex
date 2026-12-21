defmodule Retained do
  def main do
    [input] = System.argv()
    stream = Stream.resource(
      fn -> 0 end,
      fn n -> {[input <> input <> input <> input], n + 1} end,
      fn _ -> :ok end
    )

    values = Enum.take(stream, 4500)
    IO.puts(hd(values))
  end
end
