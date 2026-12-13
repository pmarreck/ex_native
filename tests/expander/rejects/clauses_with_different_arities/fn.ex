# Rejected: an fn whose clauses take different numbers of arguments.
defmodule ExpanderReject do
  def f do
    fn
      x -> x
      x, y -> {x, y}
    end
  end
end
