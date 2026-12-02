defmodule ExNative.Native.StreamSources do
  @moduledoc false

  def duplicate(value, count) when :erlang.andalso(is_integer(count), count >= 0) do
    Stream.unfold(count, fn
      0 -> nil
      remaining -> {value, remaining - 1}
    end)
  end

  def from_index, do: from_index(0)

  def from_index(offset) when is_integer(offset), do: Stream.unfold(offset, fn index -> {index, index + 1} end)

  def from_index(mapper) when is_function(mapper, 1),
    do: Stream.unfold(0, fn index -> {mapper.(index), index + 1} end)

  def repeatedly(generator) when is_function(generator, 0),
    do: Stream.unfold(nil, fn state -> {generator.(), state} end)

  def run(enumerable) do
    Enumerable.reduce(enumerable, {:cont, :ok}, fn _item, acc -> {:cont, acc} end)
    :ok
  end
end
