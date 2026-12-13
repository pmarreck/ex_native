# Rejected: a function head without a body whose argument is a pattern.
defmodule ExpanderReject do
  def f(1)
  def f(x), do: x
end
