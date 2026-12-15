# Macros run where they are called: a required module's, by an alias,
# and the module's own private one, their results expanded in the
# caller's place: quoted calls through the imports they saw, variables
# of the macro's context apart from the caller's, and arguments as the
# caller wrote them.
defmodule ExpanderCase.MacrosRun.Lib do
  defmacro twice(x), do: quote(do: unquote(x) * 2)
  defmacro const, do: 42
  defmacro pair(a, b), do: {a, b}

  defmacro hygienic(value) do
    quote do
      x = unquote(value)
      x + 1
    end
  end
end

defmodule ExpanderCase.MacrosRun do
  require ExpanderCase.MacrosRun.Lib, as: Lib

  defmacrop local_twice(x), do: quote(do: unquote(x) + unquote(x))

  def a, do: Lib.twice(21)
  def b, do: Lib.const()
  def c(y), do: Lib.pair(y, :atom)
  def d, do: Lib.hygienic(5)

  def e(x) do
    y = Lib.hygienic(x)
    {y, x}
  end

  def f, do: local_twice(3)
end
