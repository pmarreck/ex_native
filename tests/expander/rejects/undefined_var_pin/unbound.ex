# Rejected: a pin of a variable defined nowhere before the match.
defmodule ExpanderReject do
  def f(v) do
    ^x = v
  end
end
