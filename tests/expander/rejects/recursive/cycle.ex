# Rejected: three variables of a pattern that depend on one another in a
# cycle.
defmodule ExpanderRejectRecursiveCycle do
  def run([a = b, b = c, c = a]), do: {a, b, c}
end
