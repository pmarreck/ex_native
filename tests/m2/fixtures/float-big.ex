defmodule FloatBigArithmetic do
  @large Integer.pow(2, 128)
  @half Integer.pow(2, 75)
  @word Integer.pow(2, 64)
  @outside Integer.pow(2, 1024)

  def main do
    IO.puts(@large + 0.0 === 3.402823669209385e38)
    IO.puts(@large + @half + 0.0 === 3.402823669209385e38)
    IO.puts(@large + @half + 1 + 0.0 === 3.402823669209385e38)
    IO.puts(@large + @half + @word + 0.0 > 3.402823669209385e38)
    IO.puts(@large / @large === 1.0)
    IO.puts(@outside * right() === 0.0)
  end

  defp right do
    IO.puts("right")
    0.0
  end
end
