# Rejected: a call to a function two imported modules both define.
defmodule ExpanderRejectHelpers do
  def band(a, b), do: {a, b}
end

defmodule ExpanderReject do
  import Bitwise
  import ExpanderRejectHelpers
  def f, do: band(1, 2)
end
