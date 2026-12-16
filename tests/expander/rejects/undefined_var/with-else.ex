# Rejected: else reads a variable a with clause bound, which else does not
# see: its clauses expand from the variables before with.
defmodule ExpanderReject do
  def f(x) do
    with {:ok, a} <- x do
      a
    else
      _ -> a
    end
  end
end
