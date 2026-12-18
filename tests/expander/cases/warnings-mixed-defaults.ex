# Defaults beside other clauses of their function: a clause with a body
# and no defaults right after one with both warns, once; defaults in a
# head without a body before the clauses do not.
defmodule ExpanderCase.WarningsMixedDefaults do
  def pick(:a, b \\ 1), do: b
  def pick(:b, b), do: b
  def pick(:c, b), do: b

  def head(a, b \\ 1)
  def head(:a, b), do: b
  def head(:b, b), do: b
end

# A default can also be introduced by a later clause.
defmodule ExpanderCase.LaterDefaults do

  def threshold(0), do: :zero
  def threshold(x, max \\ 10), do: x < max

  def pick(:first, _), do: :first
  def pick(x, fallback \\ :last), do: {x, fallback}

  defmacro grow(0), do: 100
  defmacro grow(x, y \\ 2), do: quote(do: unquote(x) + unquote(y))
  def values, do: {grow(0), grow(7), grow(0, 1)}
end
