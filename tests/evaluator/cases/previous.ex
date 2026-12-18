defmodule EvalCase.Previous do
  def plus(x), do: x + 1
  defoverridable plus: 1
  def plus(x), do: super(x) + 2
  defoverridable plus: 1
  def plus(n), do: {super(n), super(n + 1)}
  defmacro tag(x), do: quote(do: {unquote(__CALLER__.module), unquote(x)})
  defoverridable tag: 1
  defmacro tag(x), do: super(x)
  def run, do: {plus(3), tag(10)}
end
