defmodule WrongKind do
  def hello(x), do: x
  defoverridable hello: 1
  defmacro hello(x), do: x
end
