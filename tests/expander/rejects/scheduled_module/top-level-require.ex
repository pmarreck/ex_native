# Rejected: the top level requires a module it defines, which is not
# loaded until the top level has expanded.
defmodule ExpanderRejectDefined do
  def f, do: :ok
end

require ExpanderRejectDefined
