defmodule InGuard do
  def ok(x), do: x
  defoverridable ok: 1
  def ok(x) when super(x), do: x
end
