defmodule BigZeroDivisor do
  def main do
    IO.puts("before")
    IO.puts(modulo(340282366920938463463374607431768211456, 0))
    IO.puts("after")
  end

  defp modulo(a, b), do: Integer.mod(a, b)
end
