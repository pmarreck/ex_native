# Default arguments: a public definition with one default, a private one
# with two around a required argument, one called and one left
# unreachable, a function head that declares them, and defaults that
# are calls, a macro and literals of a tuple and a map.
defmodule ExpanderCase.Defaults do
  def a(x, y \\ 1), do: x + y
  defp b(x \\ :p, y, z \\ [1]), do: {x, y, z}

  def c(x \\ 2)
  def c(x) when x > 1, do: x
  def c(_), do: 0

  def d(x, y \\ Map.new()), do: {x, y}
  def e(x \\ if(true, do: 1, else: 2)), do: x
  def f(x \\ {1, 2}, y \\ %{a: 1}), do: {x, y}

  def use_b, do: b(1)
end
