# Rejected: __STACKTRACE__ outside any try.
defmodule ExpanderReject do
  def f, do: __STACKTRACE__
end
