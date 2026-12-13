# Rejected twice in one function: both variables of a tuple are undefined.
defmodule ExpanderReject do
  def f, do: {x, y}
end
