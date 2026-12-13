# Rejected: a guard reads a variable the head does not define.
defmodule ExpanderReject do
  def f(x) when y > x, do: x
end
