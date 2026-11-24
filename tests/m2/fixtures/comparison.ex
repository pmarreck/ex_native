defmodule ScalarComparisons do
  def main do
    IO.puts(1 == 1.0)
    IO.puts(1 === 1.0)
    IO.puts(1 !== 1.0)
    IO.puts(0.0 == -0.0)
    IO.puts(0.0 === -0.0)
    IO.puts(0.0 !== -0.0)
    IO.puts(-0.0 >= 0.0)
    IO.puts(-0.0 < 0.0)
    IO.puts(1.5 > 1)
    IO.puts(-1.5 < -1)
    IO.puts(9007199254740993 > 9007199254740992.0)
    IO.puts(9007199254740993 != 9007199254740992.0)
    IO.puts(-9223372036854775808 == -9223372036854775808.0)
    IO.puts(9223372036854775807 < 9223372036854775808.0)
    IO.puts(0 < 5.0e-324)
    IO.puts(0 > -5.0e-324)
    IO.puts(:false === false)
    IO.puts(:a < "a")
    IO.puts(0 < nil)
    IO.puts("café" === "caf\u{e9}")
    IO.puts("café" >= "cafe")
    IO.puts(left() === right())
  end

  defp left do
    IO.puts("left")
    1
  end

  defp right do
    IO.puts("right")
    "1"
  end
end
