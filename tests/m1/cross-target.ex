defmodule NativeCrossTarget do
  def main do
    [name] = System.argv()
    IO.puts(name <> " says café")
    <<first::16, rest::binary>> = <<239::16, "abc">>
    IO.puts(first)
    IO.puts(rest)
  end
end
