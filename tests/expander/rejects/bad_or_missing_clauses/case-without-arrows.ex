# Rejected: a case whose do block holds no -> clauses.
defmodule ExpanderReject do
  def f(x) do
    case x do
      1
    end
  end
end
