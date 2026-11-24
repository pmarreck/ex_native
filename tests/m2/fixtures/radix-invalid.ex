defmodule RadixInvalidText do
  def main do
    IO.puts("before")
    IO.puts(String.to_integer(List.first(System.argv(), "1_000"), 16))
  end
end
