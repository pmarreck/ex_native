# Rejected: an unpinned variable as a map key in a pattern.
defmodule ExpanderReject do
  def f(%{x => 1}), do: x
end
