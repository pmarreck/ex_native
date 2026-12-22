defmodule Malformed do
  defdelegate forward(x), as: :foo
end
