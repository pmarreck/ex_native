# Rejected: a remote call in a pattern.
defmodule ExpanderReject do
  def f(Enum.count(x)), do: x
end
