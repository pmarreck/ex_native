# Rejected: bind_quoted given something other than a keyword list.
defmodule ExpanderReject do
  def f(value), do: quote(bind_quoted: [value], do: value)
end
