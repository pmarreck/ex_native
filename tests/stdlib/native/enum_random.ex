defmodule NativeEnumRandomContract do
  def main do
    :rand.seed(:exsss, {100, 200, 300})
    IO.inspect({:modern, :rand.uniform(1), :rand.uniform(9), :rand.uniform(123_456_789)})
    IO.inspect(:rand.uniform(288_230_376_151_711_744))
    IO.inspect(:rand.uniform(288_230_376_151_711_746))
    IO.inspect(:rand.uniform(340_282_366_920_938_463_463_374_607_431_768_211_456))
    IO.inspect(:rand.uniform(340_282_366_920_938_463_463_374_607_431_768_211_457))
    IO.inspect(:rand.uniform())
    IO.inspect(Enum.random([:a, :b, :c, :d]))
    IO.inspect(Enum.random(Range.new(17, 80, 3)))
    IO.inspect(Enum.random(Range.new(15, -200, -8)))
    IO.inspect(Enum.random(%{a: 1}))
    IO.inspect(Enum.random(source()))
    IO.inspect(Enum.take_random(source(), 0))
    IO.inspect(Enum.take_random([], 23))
    IO.inspect(Enum.take_random(source(), 1))
    IO.inspect(Enum.take_random(source(), 3))
    IO.inspect(Enum.take_random(Range.new(1, 5), 30))
    IO.inspect(sample_checksum(Enum.take_random(Range.new(1, 200), 128)))
    IO.inspect(sample_checksum(Enum.take_random(Range.new(1, 200), 129)))
    IO.inspect(Enum.take_random(Range.new(10, 30, 2), 4))
    empty()
    :rand.seed(:exs64, {3, 41, 59})
    IO.inspect({:legacy, :rand.uniform(1), :rand.uniform(9), :rand.uniform(1_234_567_891)})
    IO.inspect(:rand.uniform(18_446_744_073_709_551_615))
    IO.inspect(:rand.uniform(340_282_366_920_938_463_463_374_607_431_768_211_456))
    IO.inspect(Enum.take_random(Range.new(1, 80), 5))
    IO.inspect(:rand.uniform())
    :ok
  end

  # The same with processes. The other process has a generator of its own,
  # which it keeps while it waits.
  def actor do
    main()
    parent = self()

    other =
      spawn(fn ->
        :rand.seed(:exsss, {4, 5, 6})
        first = Enum.take_random([1, 2, 3, 4], 2)

        receive do
          :go -> send(parent, {first, Enum.take_random(Range.new(1, 200), 3)})
        end
      end)

    IO.inspect(Enum.take_random(Range.new(1, 200), 3))
    send(other, :go)

    receive do
      {first, second} -> IO.inspect({first, second})
    end

    IO.inspect(Enum.take_random(Range.new(1, 200), 3))
  end

  defp sample_checksum(items) do
    checksum = Enum.reduce(items, 0, fn
      item, acc when is_integer(item) -> rem(acc * 131 + item, 1_000_000_007)
      item, _ ->
        message = :erlang.iolist_to_binary(["unexpected sample entry: ", inspect(item)])
        :erlang.error(RuntimeError.exception(message))
    end)
    {length(items), checksum}
  end

  defp empty do
    Enum.random([])
  rescue
    error in Enum.EmptyError -> IO.puts(Exception.message(error))
  end

  defp source do
    Stream.resource(
      fn -> IO.puts("random:start"); 2 end,
      fn
        9 -> {:halt, 9}
        item -> IO.inspect({:sample, item}); {[item], item + 1}
      end,
      fn state -> IO.inspect({:random, :close, state}) end
    )
  end
end
