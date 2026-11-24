defmodule RadixInvalidBase do
  def main do
    IO.puts("before")
    IO.puts(Integer.to_string(4, 37))
  end
end
