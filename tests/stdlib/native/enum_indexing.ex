defmodule EnumIndexingContract do
  def main do
    IO.inspect(Enum.at([4, 5, 6], 1))
    IO.inspect(Enum.at(Range.new(2, 10, 2), -2))
    IO.inspect(Enum.at([4, 5, 6], -9, :missing))
    IO.inspect(Enum.at(resource(:positive), 2, :missing))
    IO.inspect(Enum.at(resource(:negative), -2))
    IO.inspect(Enum.slice(resource(:zero), 2, 0))
    IO.inspect(Enum.slice(resource(:stride), Range.new(1, 5, 2)))
    IO.inspect(Enum.slice(resource(:negative_end), Range.new(1, -2, 2)))
    IO.inspect(Enum.slice(resource(:amount), 2, 2))
    IO.inspect(Enum.slice(Range.new(0, 10), Range.new(2, 8, 3)))
    IO.inspect(Enum.slice([4, 5, 6], -2, 10))
    IO.inspect(Enum.slice([4, 5, 6], -6, 10))
    IO.inspect(Enum.slice(Range.new(4, 6), -8, 2))
    IO.inspect(Enum.slice(resource(:negative_beyond), -9, 2))
    IO.inspect(Enum.split(resource(:split), 2))
    IO.inspect(Enum.split([4, 5, 6], -10))
    IO.inspect(Enum.split(Range.new(10, 15), -2))
    IO.inspect(Enum.reverse_slice(resource(:reverse), 2, 8))
    IO.inspect(Enum.reverse_slice([4, 5, 6], 10, 2))
    IO.inspect(Enum.fetch!([4, 5, 6], -1))
    IO.inspect(Enum.fetch!(resource(:fetch), 2))
    show_failed_fetch()
    show_failed_stream_fetch()
  end

  defp show_failed_stream_fetch do
    Enum.fetch!(resource(:missing), 9)
  rescue
    error in Enum.OutOfBoundsError ->
      prefix = "out of bounds error at position 9 when traversing enumerable #Function<"
      IO.inspect({error.index, is_function(error.enumerable, 2), String.starts_with?(Exception.message(error), prefix)})
  end

  defp show_failed_fetch do
    Enum.fetch!([11, 12], -3)
  rescue
    error in Enum.OutOfBoundsError ->
      IO.inspect({error.__struct__, error.index, error.enumerable})
      IO.puts(Exception.message(error))
  end

  defp resource(label) do
    Stream.resource(
      fn -> IO.inspect({:start, label}); 0 end,
      fn
        6 -> IO.inspect({:exhausted, label}); {:halt, 6}
        index -> IO.inspect({:read, label, index}); {[index], index + 1}
      end,
      fn state -> IO.inspect({:close, label, state}) end
    )
  end
end
