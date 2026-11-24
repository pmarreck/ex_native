defmodule FloatZeroDivisor do
  def main do
    IO.puts("before")
    IO.puts(divide(1.0, -0.0) == 0.0)
  end

  defp divide(left, right), do: left / right
end
