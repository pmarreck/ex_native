defmodule Other do
  def other(x), do: x
  defoverridable other: 1
  def missing(x), do: super(x)
end
