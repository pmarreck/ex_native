defmodule OverrideAgain do
  defmacro value, do: :first
  defoverridable value: 0
  defmacro value, do: :second
  defoverridable value: 0
  def marker, do: value()
  defmacro value, do: :third
end
