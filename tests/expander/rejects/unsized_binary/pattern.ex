# Rejected: a binary segment without a size before the end of a pattern.
defmodule ExpanderReject do
  def f(<<x::binary, y>>), do: {x, y}
end
