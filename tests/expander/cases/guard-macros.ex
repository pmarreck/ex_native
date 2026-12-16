defmodule ExpanderCase.GuardMacros do
  defguardp positive(x) when is_integer(x) and x > 0
  defguard pair(x, y) when is_atom(y) and is_tuple(x) and elem(x, 0) == y
  defguard between(value, low, high) when low < value and value < high
  defguard any(_) when true
  defguard first(value, unused) when is_binary(value)
  def test(x) when positive(x), do: :yes
  def test(_), do: :no
  def check(x), do: positive(x)
  def check_effect(x), do: positive(IO.inspect(x))
  def accept(x, y), do: pair(x, y)
  def within(x), do: between(x, 0, 10)
  def all(x) when any(x), do: x
end
