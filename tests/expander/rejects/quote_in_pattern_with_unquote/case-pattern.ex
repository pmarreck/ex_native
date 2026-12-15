# Rejected: unquote in a quote used as a pattern.
defmodule ExpanderReject do
  def f(ast) do
    case ast do
      quote(do: unquote(x) + 1) -> x
      _ -> :none
    end
  end
end
