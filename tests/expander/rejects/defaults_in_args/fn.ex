# Rejected: a default argument in an fn.
defmodule ExpanderReject do
  def f, do: fn x \\ 1 -> x end
end
