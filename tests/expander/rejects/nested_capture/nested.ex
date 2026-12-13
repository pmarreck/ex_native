# Rejected: a capture inside a capture.
defmodule ExpanderReject do
  def f, do: &(&1 + &(&1))
end
