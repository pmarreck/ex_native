# Rejected: a remote call on an integer.
defmodule ExpanderReject do
  def f, do: 1.foo()
end
