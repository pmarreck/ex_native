defmodule StreamState do
  def main do
    [input] = System.argv()
    limit = String.to_integer(input)
    outside = {"outer", [limit]}

    stream = Stream.resource(
      fn -> {0, {outside, [0]}} end,
      fn
        {3500, saved} -> {:halt, {3500, saved}}
        {n, _saved} ->
          item = {outside, [n]}
          {[{item, item}], {n + 1, item}}
      end,
      fn state -> IO.inspect(state) end
    )

    taken = Enum.take(stream, limit)
    IO.inspect(hd(taken))
    IO.inspect(outside)
  end
end
