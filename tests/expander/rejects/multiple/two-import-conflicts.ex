# Rejected twice: two imported functions the module also defines, logged
# after a head without a body, and in the reverse order of their names.
defmodule ExpanderReject do
  def hd(list), do: list
  def length(list), do: list
  def only_head(x)
  def f(list), do: {hd(list), length(list)}
end
