defmodule Malformed do
  defdelegate forward(x), to: __MODULE__
end
