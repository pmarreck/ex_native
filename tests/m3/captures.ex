defmodule NativeCaptures do
  def main do
    callback = &decorate/1
    IO.puts(callback === &decorate/1)
    IO.puts(callback === &other/1)
    IO.puts(invoke(callback, "passed"))
    IO.puts(selected().(observed("argument")))
    printer = &IO.puts/1
    printer.("remote")
  end

  defp invoke(callback, value), do: callback.(value)
  defp decorate(value), do: value
  defp other(value), do: value

  defp selected do
    IO.puts("receiver")
    &decorate/1
  end

  defp observed(value) do
    IO.puts(value)
    value
  end
end
