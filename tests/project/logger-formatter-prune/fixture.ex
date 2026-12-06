defmodule NativeLoggerFormatterPrune do
  def main do
    IO.inspect(Logger.Formatter.prune(<<>>))
    IO.inspect(Logger.Formatter.prune("Καλημέρα 🍊"))
    IO.inspect(Logger.Formatter.prune(<<255, 128, ?x, 192, 175>>))
    IO.inspect(Logger.Formatter.prune(<<240, 159>>))
    IO.inspect(Logger.Formatter.prune(<<237, 160, 128>>))
    IO.inspect(Logger.Formatter.prune(<<1::1>>))
    IO.inspect(Logger.Formatter.prune([]))
    IO.inspect(Logger.Formatter.prune([0, 0xD800, 0x10FFFF, 0x110000, -1, :invalid]))
    IO.inspect(Logger.Formatter.prune([0, [<<255>>, -1], {:not, :char}]))
    IO.inspect(Logger.Formatter.prune([0, <<255>> | <<240, 159>>]))
    IO.inspect(Logger.Formatter.prune([0 | :invalid]))
    IO.inspect(Logger.Formatter.prune(%{invalid: :entry}))
    IO.puts("completed")
  end

  def binary_matrix do
    Enum.each(Range.new(0, 65_535, 1), fn value ->
      pruned = Logger.Formatter.prune(<<value::16>>)
      size = byte_size(pruned)
      :ok = IO.write(<<size, pruned::binary>>)
    end)
  end
end
