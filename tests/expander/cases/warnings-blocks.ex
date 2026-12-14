# Code whose value is lost and clauses out of place: a number, a string
# and a variable before a block's end, 0.0 in a pattern, and clauses of a
# function apart from each other or after its head.
defmodule ExpanderCase.WarningsBlocks do
  def literal(x) do
    1_000_000
    "text"
    x
  end

  def variable(x) do
    x
    :done
  end

  def zero(0.0), do: :zero
  def zero(+0.0), do: :plus
  def zero(_), do: :other

  def first(:a), do: 1
  def second, do: 2
  def first(:b), do: 3

  def arity(:x), do: 1
  def arity(a, b), do: {a, b}
  def arity(:y), do: 2

  def headed(:x), do: 1
  def headed(value)
end
