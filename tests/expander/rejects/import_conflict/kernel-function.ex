# Rejected: a function calls Kernel's length/1, which the module also
# defines.
defmodule ExpanderReject do
  def length(list), do: list
  def f(list), do: length(list)
end
