# Anonymous calls, field access on a variable, function heads without a
# body, clauses in several definitions, and a second module in the file.
defmodule ExpanderCase.Calls do
  def apply_fun(fun, x), do: fun.(x)
  def field(map), do: map.key
  def nested(map), do: map.inner.value

  def head(x)
  def head(x), do: x

  def literal(:a), do: 1
  def literal(:b), do: 2
  def literal(:c), do: 3

  def mixed(0), do: :zero
  def mixed(n), do: n
end

defmodule ExpanderCase.Second do
  def call, do: ExpanderCase.Calls.mixed(1)
end
