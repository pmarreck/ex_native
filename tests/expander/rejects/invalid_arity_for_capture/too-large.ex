# Rejected: a capture's arity past 255.
defmodule ExpanderReject do
  def f, do: &length/256
end
