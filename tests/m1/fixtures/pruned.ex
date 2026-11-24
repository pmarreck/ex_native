defmodule Hello do
  def main, do: IO.puts("hello world")

  def unreachable do
    spawn(fn -> IO.puts("should never run") end)
    IO.puts(340282366920938463463374607431768211456)
  end
end
