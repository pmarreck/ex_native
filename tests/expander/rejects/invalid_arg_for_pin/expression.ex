# Rejected: a pin of an expression rather than a variable.
defmodule ExpanderReject do
  def f(x, y) do
    ^(x + 1) = y
  end
end
