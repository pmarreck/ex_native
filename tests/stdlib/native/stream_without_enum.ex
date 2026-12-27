defmodule StreamWithoutEnum do
  # A program that names Stream and nothing of Enum. The helpers that take the
  # items of a stream need their own helpers here, too.
  def main do
    doubled = Stream.map([1, 2, 3], fn n -> n * 2 end)
    :ok = Stream.run(Stream.each(doubled, fn n -> IO.inspect(n) end))
    IO.inspect(is_function(doubled) or is_map(doubled))
  end
end
