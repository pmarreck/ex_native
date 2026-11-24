defmodule BigBitwise do
  import Bitwise

  def main do
    IO.puts(bsl(1, 63))
    IO.puts(bor(bsl(1, 128), 3))
    IO.puts(bnot(bsl(1, 128)))
    IO.puts(band(-3, bsl(1, 128)))
    IO.puts(bxor(bsl(-1, 128), 1))
    IO.puts(bsr(bsl(-1, 128) - 1, 128))
    IO.puts(bsr(bsl(1, 128), 127))
    IO.puts(bsr(-1, bsl(1, 128)))
    IO.puts(bsl(1, bsl(-1, 128)))
    IO.puts(bsl(0, bsl(1, 128)))
    IO.puts(bsr(0, bsl(-1, 128)))
    IO.puts(bsr(bsl(1, 4_194_239), 4_194_239))
    IO.puts("before limit")
    IO.puts(bsl(2, 4_194_239))
  end
end
