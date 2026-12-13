# Patterns: nested and parallel matches, pins, underscores and a variable
# repeated in one pattern.
defmodule ExpanderCase.Patterns do
  def tuples do
    {a, b} = {1, 2}
    x = y = a + b
    {c = d} = {x}
    {e, e} = {y, y}
    [h | t] = [c, d, e]
    [_, _ | rest] = t
    {h, rest}
  end

  def pins(value) do
    expected = value
    ^expected = value
    {^expected, _ignored} = {value, :other}
    expected
  end

  def arguments({key, value} = pair, [first | _]) do
    {key, value, pair, first}
  end

  def rebound(n) do
    n = n * 2
    n = n + 1
    n
  end

  def numbers(-1), do: :minus_one
  def numbers(+2), do: :two
  def numbers(n), do: n
end
