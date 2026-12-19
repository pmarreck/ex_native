defmodule ExpanderCase.HiddenClauses do
  def plus(0), do: :zero
  def plus(n), do: n
  def plus(a, b \\ 2), do: a + b
  def zero(), do: 0
  def zero(n \\ 1), do: n
  defmacro build(_), do: 1
  defmacro build(_, _ \\ 2), do: 2

  def equal(a, a), do: a
  def equal(a, b, c \\ 1), do: {a, b, c}
  def number(a) when is_number(a), do: a
  def number(a, b \\ 1), do: {a, b}
  def bound(a = b), do: {a, b}
  def bound(a, b \\ 2), do: {a, b}
  def pair(_, _), do: :ok
  def pair(a, b, c \\ 2), do: {a, b, c}

  def value(v), do: v
  def value(0), do: 0
  def value(:nil), do: nil
end

defmodule ExpanderCase.HiddenSuppressed do
  @compile :nowarn_nomatch
  def plus(n), do: n
  def plus(a, b \\ 1), do: a + b
end
