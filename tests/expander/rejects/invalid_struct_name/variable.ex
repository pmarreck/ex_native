# Rejected: a struct built with a variable as its name.
defmodule ExpanderReject do
  def f(x), do: %x{}
end
