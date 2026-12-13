# Rejected: a block inside a capture.
defmodule ExpanderReject do
  def f, do: &(&1; 2)
end
