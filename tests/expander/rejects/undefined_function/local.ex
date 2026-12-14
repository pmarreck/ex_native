# Rejected: a function calls a local function that the module neither
# defines nor imports, which Elixir's type checker finds after expansion.
defmodule ExpanderRejectUndefinedLocal do
  def run(x), do: missing(x) + 1
end
