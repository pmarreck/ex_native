# Rejected: a field read with parentheses in a guard.
defmodule ExpanderReject do
  def f(m) when m.a() == 1, do: m
end
