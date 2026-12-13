# Rejected: a remote function that guards may not call.
defmodule ExpanderReject do
  def f(x) when Enum.count(x) > 0, do: x
end
