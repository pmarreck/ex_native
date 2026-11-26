defmodule ProjectModel do
  defstruct [:value]
  def new(value), do: %__MODULE__{value: value}
end
