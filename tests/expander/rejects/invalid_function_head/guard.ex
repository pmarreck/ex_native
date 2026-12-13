# Rejected: a guard on a function head without a body.
defmodule ExpanderReject do
  def f(x) when is_integer(x)
  def f(x), do: x
end
