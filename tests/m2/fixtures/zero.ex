defmodule ZeroDivisor do
  def main do
    IO.puts("before")
    IO.puts(quotient(23, 0))
    IO.puts("after")
  end

  defp quotient(a, b), do: div(a, b)
end
