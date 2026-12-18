defmodule WrongArity do
  def count(x), do: x
  defoverridable count: 1
  def count(x), do: super(x, x)
end
