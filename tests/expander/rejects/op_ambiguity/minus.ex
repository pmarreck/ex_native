# Rejected: `a -1`, a call of a or a subtraction, where a is a variable.
defmodule ExpanderReject do
  def f(a), do: a -1
end
