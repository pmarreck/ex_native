defmodule NativeInspectStyles do
  def main do
    [text] = System.argv()
    number = String.to_integer(text)
    IO.puts(inspect({number, -number, 0}, base: :hex, pretty: true, width: 12))
    IO.puts(inspect(<<255, 0, 12::4>>, base: :octal, limit: 2))
    IO.puts(inspect(<<255, 0, 65>>, binaries: :as_strings, printable_limit: 2, base: :hex))
    IO.puts(inspect("café🍊", binaries: :as_binaries, base: :binary, pretty: true, width: 17))
    IO.puts(inspect("", binaries: :as_binaries, limit: 0))
    IO.puts(inspect([0, 0x85, 0xA0, ?🍊], charlists: :as_charlists))
    IO.puts(inspect([?a, ?猫 | nil], charlists: :as_charlists, printable_limit: 2))
    IO.puts(inspect([?a, ?猫 | nil], charlists: :as_charlists, printable_limit: 3))
    IO.puts(inspect(~c"hello", charlists: :as_lists, base: :hex, limit: 2))
  end
end

defmodule NativeInspectRange do
  def main do
    [first, last, step] = Enum.map(System.argv(), &String.to_integer/1)
    range = Range.new(first, last, step)
    IO.inspect(range)
    IO.puts(inspect({range, [range]}, base: :hex, pretty: true, width: 12))
    IO.puts(inspect(range, limit: 0, base: :binary))
  end
end
