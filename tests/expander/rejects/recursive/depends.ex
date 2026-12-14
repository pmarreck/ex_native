# Rejected: two matches in one pattern that each make x depend on y.
defmodule ExpanderRejectRecursiveDepends do
  def run({x = y, x = {:ok, y}}), do: {x, y}
end
