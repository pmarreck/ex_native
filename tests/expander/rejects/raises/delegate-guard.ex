defmodule Malformed do
  defdelegate forward(x) when is_integer(x), to: Example
end
