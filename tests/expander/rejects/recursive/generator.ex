# Rejected: a comprehension's generator whose pattern's variable depends
# on itself.
defmodule ExpanderRejectRecursiveGenerator do
  def run(list), do: for(x = [x] <- list, do: x)
end
