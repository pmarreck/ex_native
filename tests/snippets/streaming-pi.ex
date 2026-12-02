defmodule StreamingPi do
  # @compile [:native, {:hipe, [:o3]}]

  defp i(thing) do
    IO.inspect(thing, width: :infinity, limit: 100_000, printable_limit: 100_000, pretty: true)
  end

  # It might be possible to parallelize this if you precompute the states below at intervals like
  # 100, 200, ... 1000
  # then 2000, 3000, 4000... 10000 etc. and then store it somewhere.
  # Or some more clever exponentially-growing interval.
  # One thing to note though is that the intermediate values are HUGE.
  def stream(start) do
    Stream.resource(
      fn ->
        start
      end,
      fn
        {q, r, t, k, n, l, c} when 4 * q + r - t < n * t ->
          i({q, r, t, k, n, l, c})
        # IO.inspect(Process.info(self())) &&
          # if rem(c, 100) == 0 do
          #   IO.inspect {q, r, t, k, n, l, c}
          # end
          {[n], {q * 10, 10 * (r - n * t), t, k, div(10 * (3 * q + r), t) - 10 * n, l, c + 1}}
        {q, r, t, k, n, l, c} ->
          i({q, r, t, k, n, l, c})
          {[], {q * k, (2 * q + r) * l, t * l, k + 1, div(q * 7 * k + 2 + r * l, t * l), l + 2, c}}
      end,
      fn s -> s end
    )
  end

  def stream do
    stream({1, 0, 1, 1, 3, 3, 0})
  end

end

defmodule NativeStreamingPi do
  def main do
    [count] = System.argv()
    digits = Enum.take(StreamingPi.stream(), String.to_integer(count))
    IO.inspect(digits, width: :infinity)
  end
end

defmodule NativeStreamingPiCli do
  alias StreamingPi, as: Pi

  def main do
    count = String.to_integer(List.first(System.argv()))
    IO.puts(:stderr, :erlang.iolist_to_binary(["Computing first ", Integer.to_string(count), " digits of Pi..."]))
    raw_string = Enum.join(Enum.take(Pi.stream(), count))
    <<_three, rest::binary>> = raw_string
    IO.puts(:erlang.iolist_to_binary(["3.", rest]))
  end
end

defmodule StreamingPiResourceReduction do
  def main do
    [count] = System.argv()
    IO.inspect(digits(String.to_integer(count)), width: :infinity)
  end

  defp digits(0), do: []
  defp digits(count) when count > 0 do
    {:halted, {0, reversed}} = Enumerable.reduce(StreamingPi.stream(), {:cont, {count, []}}, fn digit, {left, acc} ->
      status = case left do
        1 -> :halt
        _ -> :cont
      end
      {status, {left - 1, [digit | acc]}}
    end)

    Enum.reverse(reversed)
  end
end
