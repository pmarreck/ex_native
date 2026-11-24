defmodule NativeStrictBooleans do
  def main do
    value = List.first(System.argv(), "yes") === "yes"
    IO.puts(value and right())
    IO.puts(value or right())
    IO.puts(not value)
  end

  def invalid_and do
    IO.puts("before")
    value = List.first(System.argv(), nil)
    value and right()
  end

  def invalid_or do
    IO.puts("before")
    value = List.first(System.argv(), "word")
    value or right()
  end

  def invalid_not do
    IO.puts("before")
    not List.first(System.argv(), nil)
  end

  defp right do
    IO.puts("right evaluated")
    "right"
  end
end
