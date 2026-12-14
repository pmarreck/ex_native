# Rejected: a match in a function's body whose pattern's variables depend
# on themselves.
defmodule ExpanderRejectRecursiveMatch do
  def run(value) do
    (x = y = {x, y}) = value
    x
  end
end
