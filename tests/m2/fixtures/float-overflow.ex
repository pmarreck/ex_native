defmodule FloatOverflow do
  def main do
    IO.puts("before")
    IO.puts(multiply(1.7976931348623157e308, 2.0) == 0.0)
  end

  defp multiply(left, right), do: left * right
end
