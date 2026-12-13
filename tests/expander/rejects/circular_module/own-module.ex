# Rejected: a module requiring itself while it is being defined.
defmodule ExpanderReject do
  require ExpanderReject
  def f, do: :ok
end
