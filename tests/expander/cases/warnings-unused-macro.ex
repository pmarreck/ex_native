# A private macro no call reaches.
defmodule ExpanderCase.WarningsUnusedMacro do
  defmacrop secret(x), do: x
  def f, do: :ok
end
