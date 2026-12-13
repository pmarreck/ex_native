# Rejected: a case clause with two patterns.
defmodule ExpanderReject do
  def f(x) do
    case x do
      a, b -> {a, b}
    end
  end
end
