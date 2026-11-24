defmodule PutCases do
  def main do
    display("café")
    display_atom(:ready)
    display_integer(-47)
    IO.puts("")
    IO.puts("end\n")
    IO.puts("left\0right")
    IO.puts(nil)
  end

  defp display(text), do: IO.puts(text)
  defp display_atom(atom), do: IO.puts(atom)
  defp display_integer(integer), do: IO.puts(integer)
end
