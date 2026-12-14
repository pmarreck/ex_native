# Rejected: a function named by an alias.
defmodule ExpanderRejectNoAlias do
  def run(x), do: x
  def Name, do: 1
end
