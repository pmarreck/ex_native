# Each module is a program of its own, which check-alone.sh cuts out of this
# file. Enum.max/1 and min/1 need a helper for most sources, which another call
# such as max_by/2 used to load.

defmodule ExtremaAlone.Case01 do
  def main do
    IO.inspect(Enum.max(1..4))
  end
end

defmodule ExtremaAlone.Case02 do
  def main do
    IO.inspect(Enum.min(1..4))
  end
end

defmodule ExtremaAlone.Case03 do
  def main do
    IO.inspect(Enum.max([3, 1, 2]))
  end
end

defmodule ExtremaAlone.Case04 do
  def main do
    IO.inspect(Enum.min([3, 1, 2]))
  end
end

defmodule ExtremaAlone.Case05 do
  def main do
    IO.inspect(Enum.max(Stream.map([1, 3, 2], fn n -> n * 2 end)))
  end
end

defmodule ExtremaAlone.Case06 do
  def main do
    IO.inspect(Enum.min(Stream.map([1, 3, 2], fn n -> n * 2 end)))
  end
end

defmodule ExtremaAlone.Case07 do
  def main do
    IO.inspect(Enum.max([{1, 2}, {3, 4}]))
  end
end

defmodule ExtremaAlone.Case08 do
  def main do
    IO.inspect(Enum.min([{1, 2}, {3, 4}]))
  end
end

defmodule ExtremaAlone.Case09 do
  def main do
    IO.inspect(Enum.max(%{a: 1, b: 2}))
  end
end

defmodule ExtremaAlone.Case10 do
  def main do
    IO.inspect(Enum.min(%{a: 1, b: 2}))
  end
end

defmodule ExtremaAlone.Case11 do
  def main do
    IO.inspect(Enum.max(MapSet.new([3, 1])))
  end
end

defmodule ExtremaAlone.Case12 do
  def main do
    IO.inspect(Enum.min(MapSet.new([3, 1])))
  end
end

defmodule ExtremaAlone.Case13 do
  def main do
    IO.inspect(Enum.max([1.5, 2.5, 0.5]))
  end
end

defmodule ExtremaAlone.Case14 do
  def main do
    IO.inspect(Enum.min([1.5, 2.5, 0.5]))
  end
end

defmodule ExtremaAlone.Case15 do
  def main do
    first = length(System.argv()) + 1
    IO.inspect(Enum.max(first..0//1))
  rescue
    error in Enum.EmptyError -> IO.puts(Exception.message(error))
  end
end

defmodule ExtremaAlone.Case16 do
  def main do
    first = length(System.argv()) + 1
    IO.inspect(Enum.min(first..0//1))
  rescue
    error in Enum.EmptyError -> IO.puts(Exception.message(error))
  end
end

defmodule ExtremaAlone.Case17 do
  def main do
    # The helper that this loads used to hide the missing one.
    IO.inspect({Enum.max(1..4), Enum.max_by(1..4, fn n -> -n end)})
  end
end
