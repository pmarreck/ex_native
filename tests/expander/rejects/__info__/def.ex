# Rejected: a definition of __info__/1, which Elixir defines in every
# module.
defmodule ExpanderRejectInfo do
  def __info__(key), do: key
end
