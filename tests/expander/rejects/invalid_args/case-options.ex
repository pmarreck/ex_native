# Rejected: case given options that are not a list.
defmodule ExpanderReject do
  def f(x), do: case(x, 1)
end
