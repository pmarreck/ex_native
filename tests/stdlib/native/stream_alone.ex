# Each module is a program of its own, which check-alone.sh cuts out of this
# file, so that no other call can load the helper that its call needs.
defmodule StreamAlone.Case01 do
  def main do
    stream = Stream.map([1, 2], fn n -> n end)
    IO.inspect(Enum.reduce(stream, 0, fn n, sum -> n + sum end))
  end
end

defmodule StreamAlone.Case02 do
  def main do
    stream = Stream.unfold(3, fn n -> if n == 0, do: nil, else: {n, n - 1} end)
    IO.inspect(Enum.reduce(stream, 0, fn n, sum -> n + sum end))
  end
end

defmodule StreamAlone.Case03 do
  def main do
    stream =
      Stream.resource(
        fn -> 1 end,
        fn n -> if n > 3, do: {:halt, n}, else: {[n], n + 1} end,
        fn _ -> :ok end
      )

    IO.inspect(Enum.reduce(stream, 0, fn n, sum -> n + sum end))
  end
end

defmodule StreamAlone.Case04 do
  def main do
    stream = Stream.take(Stream.iterate(1, fn n -> n + 1 end), 3)
    IO.inspect(Enum.reduce(stream, 0, fn n, sum -> n + sum end))
  end
end

defmodule StreamAlone.Case05 do
  def main do
    stream = Stream.take(Stream.cycle([1, 2]), 5)
    IO.inspect(Enum.reduce(stream, 0, fn n, sum -> n + sum end))
  end
end

defmodule StreamAlone.Case06 do
  def main do
    stream = Stream.concat([1], [2])
    IO.inspect(Enum.reduce(stream, 0, fn n, sum -> n + sum end))
  end
end

defmodule StreamAlone.Case07 do
  def main do
    stream = Stream.flat_map([1, 2], fn n -> [n, n] end)
    IO.inspect(Enum.reduce(stream, 0, fn n, sum -> n + sum end))
  end
end

defmodule StreamAlone.Case08 do
  def main do
    stream = Stream.chunk_every([1, 2, 3], 2)
    IO.inspect(Enum.reduce(stream, 0, fn chunk, sum -> length(chunk) + sum end))
  end
end

defmodule StreamAlone.Case09 do
  def main do
    stream = Stream.zip([1, 2], [3, 4])
    IO.inspect(Enum.reduce(stream, 0, fn {a, b}, sum -> a * b + sum end))
  end
end

defmodule StreamAlone.Case10 do
  def main do
    stream = Stream.unfold(3, fn n -> if n == 0, do: nil, else: {n, n - 1} end)
    IO.inspect(Enum.map(stream, fn n -> n + 1 end))
  end
end

defmodule StreamAlone.Case11 do
  def main do
    stream = Stream.unfold(3, fn n -> if n == 0, do: nil, else: {n, n - 1} end)
    IO.inspect(Enum.each(stream, fn n -> n + 1 end))
  end
end

defmodule StreamAlone.Case12 do
  def main do
    stream = Stream.unfold(3, fn n -> if n == 0, do: nil, else: {n, n - 1} end)
    IO.inspect(Enum.sum(stream))
  end
end

defmodule StreamAlone.Case13 do
  def main do
    stream = Stream.unfold(3, fn n -> if n == 0, do: nil, else: {n, n - 1} end)
    IO.inspect(Enum.filter(stream, fn n -> n > 1 end))
  end
end

defmodule StreamAlone.Case14 do
  def main do
    stream = Stream.unfold(3, fn n -> if n == 0, do: nil, else: {n, n - 1} end)
    IO.inspect(Enum.flat_map(stream, fn n -> [n, n] end))
  end
end

defmodule StreamAlone.Case15 do
  def main do
    stream = Stream.unfold(3, fn n -> if n == 0, do: nil, else: {n, n - 1} end)
    IO.inspect(Enum.split_with(stream, fn n -> n > 1 end))
  end
end

defmodule StreamAlone.Case16 do
  def main do
    stream = Stream.unfold(3, fn n -> if n == 0, do: nil, else: {n, n - 1} end)
    IO.inspect(Enum.dedup(stream))
  end
end

defmodule StreamAlone.Case17 do
  def main do
    stream = Stream.unfold(3, fn n -> if n == 0, do: nil, else: {n, n - 1} end)
    IO.inspect(Enum.uniq(stream))
  end
end

defmodule StreamAlone.Case18 do
  def main do
    stream = Stream.unfold(3, fn n -> if n == 0, do: nil, else: {n, n - 1} end)
    IO.inspect(Enum.reverse(stream))
  end
end

defmodule StreamAlone.Case19 do
  def main do
    stream = Stream.unfold(3, fn n -> if n == 0, do: nil, else: {n, n - 1} end)
    IO.inspect(Enum.join(stream))
  end
end

defmodule StreamAlone.Case20 do
  def main do
    stream = Stream.unfold(3, fn n -> if n == 0, do: nil, else: {n, n - 1} end)
    IO.inspect(Enum.join(stream, ", "))
  end
end

defmodule StreamAlone.Case21 do
  def main do
    stream = Stream.unfold(3, fn n -> if n == 0, do: nil, else: {n, n - 1} end)
    IO.inspect(Enum.map_join(stream, ", ", fn n -> n + 1 end))
  end
end

defmodule StreamAlone.Case22 do
  def main do
    stream = Stream.unfold(3, fn n -> if n == 0, do: nil, else: {n, n - 1} end)
    IO.inspect(map_size(Map.new(stream, fn n -> {n, n} end)))
  end
end

defmodule StreamAlone.Case23 do
  def main do
    stream = Stream.map([1, 2, 3], fn n -> n end)
    IO.inspect(Enum.fetch(stream, 1))
  end
end

defmodule StreamAlone.Case24 do
  def main do
    stream = Stream.map([1, 2, 3], fn n -> n end)
    IO.inspect(Enum.fetch(stream, -1))
  end
end

defmodule StreamAlone.Case25 do
  def main do
    stream = Stream.unfold(3, fn n -> if n == 0, do: nil, else: {n, n - 1} end)
    IO.inspect(Enum.fetch(stream, 1))
  end
end

defmodule StreamAlone.Case26 do
  def main do
    stream = Stream.map([1, 2, 3], fn n -> n end)
    IO.inspect(Enum.find_index(stream, fn n -> n == 2 end))
  end
end
