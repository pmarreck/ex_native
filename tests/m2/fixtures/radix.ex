defmodule RadixConversions do
  def main do
    IO.puts(Integer.to_string(255, 16))
    IO.puts(Integer.to_string(-35, 36))
    IO.puts(Integer.to_string(-9_223_372_036_854_775_808, 2))
    IO.puts(Integer.to_string(42))
    IO.puts(Integer.to_string(0, 9))
    IO.puts(String.to_integer("+42"))
    IO.puts(String.to_integer("aB", 16))
    IO.puts(String.to_integer("-0", 2))
    IO.puts(String.to_integer("-9223372036854775808"))
  end
end
