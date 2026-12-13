# Rejected: a variable read that nothing defined.
defmodule ExpanderReject do
  def f, do: x
end
