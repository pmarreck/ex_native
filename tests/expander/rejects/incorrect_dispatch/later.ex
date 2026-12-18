defmodule BeforeMacro do
  def test(x), do: thing(x)
  defmacro thing(x), do: x
end
