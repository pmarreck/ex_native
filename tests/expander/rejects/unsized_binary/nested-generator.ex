# The inner binary must have a known size before flattening the generator.
defmodule ExpanderReject do
  def f(data), do: for(<<(<<x::binary>> <- data)>>, do: x)
end
