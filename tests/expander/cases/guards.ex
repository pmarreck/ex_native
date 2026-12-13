# Guards: Kernel's guard functions as Erlang's, alternatives with when,
# and the guard rewrites of elem/2 and is_map_key/2.
defmodule ExpanderCase.Guards do
  def kind(x) when is_integer(x) when is_float(x), do: :number
  def kind(x) when is_atom(x), do: :atom
  def kind(_), do: :other

  def first(t) when elem(t, 0) == :ok, do: elem(t, 1)
  def first(m) when is_map_key(m, :key), do: :map
  def first(l) when length(l) > 0, do: hd(l)
  def first(t) when tuple_size(t) == 3 when map_size(t) == 0, do: t

  def bounded(n) when n >= 0 when n < -100, do: abs(n)
  def bounded(n), do: -n
end
