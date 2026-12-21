defmodule Hello do
  def main do
    [name] = System.argv()
    IO.puts("Hello, " <> name <> "!")
  end
end
