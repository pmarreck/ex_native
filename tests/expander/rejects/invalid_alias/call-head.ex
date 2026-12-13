# Rejected: an alias whose head is a call.
defmodule ExpanderReject do
  def f, do: foo().Bar
end
