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
