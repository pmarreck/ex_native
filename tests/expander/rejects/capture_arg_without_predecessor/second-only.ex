# Rejected: &2 with no &1.
defmodule ExpanderReject do
  def f, do: &{&2}
end
