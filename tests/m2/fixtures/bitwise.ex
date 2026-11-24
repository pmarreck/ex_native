defmodule BoundedBitwise do
  import Bitwise

  def main do
    IO.puts(band(9, 3))
    IO.puts(9 &&& -3)
    IO.puts(9 ||| 3)
    IO.puts(bxor(-9, 3))
    IO.puts(bnot(0))
    IO.puts(bnot(-9_223_372_036_854_775_808))
    IO.puts(-1 <<< 63)
    IO.puts(-5 >>> 2)
    IO.puts(-8 <<< -2)
    IO.puts(5 >>> -2)
    IO.puts(1 <<< -9_223_372_036_854_775_808)
    IO.puts(-1 >>> 9_223_372_036_854_775_807)
    IO.puts(0 <<< 9_223_372_036_854_775_807)
  end
end
