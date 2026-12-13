# Rejected: receive's after with two clauses.
defmodule ExpanderReject do
  def f do
    receive do
      x -> x
    after
      1 -> :one
      2 -> :two
    end
  end
end
