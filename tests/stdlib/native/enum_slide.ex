defmodule NativeEnumSlideContract do
  def main do
    items = [:a, :b, :c, :d, :e, :f, :g]
    IO.inspect(Enum.slide(items, 4, 2))
    IO.inspect(Enum.slide(items, 1..3, 5))
    IO.inspect(Enum.slide(items, 3..5, 0))
    IO.inspect(Enum.slide(items, -3..-2//1, -6))
    IO.inspect(Enum.slide(items, -40..-1//1, -7))
    IO.inspect(Enum.slide(items, 2, -1))
    IO.inspect(Enum.slide(items, 4, -9))
    IO.inspect(Enum.slide(items, 1..3//1, 1))
    IO.inspect(Enum.slide(items, 1..3//1, 90))
    IO.inspect(Enum.slide(items, 90..92//1, 2))
    IO.inspect(Enum.slide(items, 3..8//1, 1))
    IO.inspect(Enum.slide(items, 4..2//1, 1))
    IO.inspect(Enum.slide([], -1, -1))
    IO.inspect(Enum.slide(5..19//2, 1..3, -1))
    IO.inspect(Enum.slide(1..6, -3..-2//1, 0))

    try do
      Enum.slide(items, 1..5//2, 0)
    rescue
      exception in ArgumentError -> IO.puts(exception.message)
    end

    try do
      Enum.slide(source(), 1..4//1, 3)
    rescue
      exception in ArgumentError -> IO.puts(exception.message)
    end

    IO.inspect(Enum.slide(source(), 1..2, 4))
    IO.inspect(Enum.slide(source(), -3..-2//1, -1))
    :ok
  end

  defp source do
    Stream.resource(
      fn -> IO.puts("slide:start"); 1 end,
      fn
        5 -> {:halt, 5}
        value -> IO.puts("slide:read:#{value}"); {[value], value + 1}
      end,
      fn state -> IO.puts("slide:close:#{state}") end
    )
  end
end
