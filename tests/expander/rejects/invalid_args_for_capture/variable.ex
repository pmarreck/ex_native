# Rejected: a capture of a bare variable.
defmodule ExpanderReject do
  def f(x), do: &x
end
