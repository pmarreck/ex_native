# Rejected: a definition's pattern whose variable depends on itself.
defmodule ExpanderRejectRecursiveItself do
  def run(x = {x}), do: x
end
