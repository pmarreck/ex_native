# Rejected: a case in a pattern.
defmodule ExpanderReject do
  def f(x) do
    case(x, do: (_ -> 1)) = x
  end
end
