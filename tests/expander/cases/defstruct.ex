# Structs: fields given out of order, with list, string, tuple, map and
# computed defaults, an empty struct, a struct built in its own module
# and in a later one, matched in a pattern, a def on each side of
# defstruct, and two clauses separated by defstruct without a warning.
defmodule ExpanderCase.Defstruct.Item do
  def before, do: :before
  defstruct [:b, a: 1, labels: ["x"], note: "", size: 2 * 3, pair: {1, 2, 3}, opts: %{a: 1}]
  def make(x), do: %ExpanderCase.Defstruct.Item{b: x}
  def a(%ExpanderCase.Defstruct.Item{a: a}), do: a
end

defmodule ExpanderCase.Defstruct.Empty do
  def describe(x), do: if(x, do: :ok)
  defstruct []
  def make, do: %ExpanderCase.Defstruct.Empty{}
end

defmodule ExpanderCase.Defstruct.User do
  alias ExpanderCase.Defstruct.Item
  def plain, do: %Item{}
  def given(x), do: %Item{note: x, a: 2}
end

defmodule ExpanderCase.Defstruct.Split do
  def f(1), do: :one
  defstruct [:x]
  def f(2), do: :two
end
