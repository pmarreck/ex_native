# Rejected once: a utf8 segment with a size and a sign, where Elixir names
# only the size.
defmodule ExpanderReject do
  def f(x), do: <<x::utf8-signed-size(8)>>
end
