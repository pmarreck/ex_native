defmodule Pressure do
  def main do
    [input] = System.argv()
    stream = Stream.resource(
      fn -> {0, ""} end,
      fn
        {12000, state} -> {:halt, {12000, state}}
        {n, _} ->
          text = input <> input <> input <> input
          if n < 4088 do
            {[text], {n + 1, ""}}
          else
            {[], {n + 1, text}}
          end
      end,
      fn _ -> :ok end
    )
    IO.puts(hd(Enum.take(stream, 4500)))
  end
end
