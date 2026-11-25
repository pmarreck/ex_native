defmodule NativeClosurePin do
  def main do
    add1 = &(&1 + 1)
    add2 = fn p -> p + 2 end
    ^add1 = add1
    IO.puts(add1.(17))
    IO.puts(add2.(17))
  end
end
