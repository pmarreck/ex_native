# Rejected: -> clauses in a comprehension without reduce.
defmodule ExpanderReject do
  def f(l) do
    for x <- l do
      y -> y + x
    end
  end
end
