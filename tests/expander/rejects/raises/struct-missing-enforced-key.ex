# Rejected: a struct built without a key it enforces.
defmodule ExpanderReject do
  def f, do: %Date{year: 1}
end
