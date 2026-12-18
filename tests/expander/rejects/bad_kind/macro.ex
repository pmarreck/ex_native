defmodule WrongKind do
  defmacro hello(x), do: x
  defoverridable hello: 1
  def hello(x), do: x
end
