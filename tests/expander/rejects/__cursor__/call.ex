# Rejected: __cursor__, which only code completion may hold.
defmodule ExpanderReject do
  def f, do: __cursor__()
end
