# Rejected: a variable bound in one argument of a call is not readable in
# another.
defmodule ExpanderReject do
  def f(v), do: {(w = v), w}
end
