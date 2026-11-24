defmodule RadixBigConversions do
  def main do
    IO.puts(Integer.to_string(String.to_integer(List.first(System.argv(), "-80000000000000000000000000000000"), 16), 16))
    IO.puts(Integer.to_string(340282366920938463463374607431768211456))
    IO.puts(String.to_integer("340282366920938463463374607431768211456"))
  end
end
