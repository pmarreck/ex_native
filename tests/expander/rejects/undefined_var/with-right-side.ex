# Rejected: a variable a with clause's expression binds, read in do. The
# expression's bindings are not readable after it, in its pattern, the
# later clauses or do.
defmodule ExpanderReject do
  def f(x) do
    with {:ok, a} <- (b = x), do: {a, b}
  end
end
