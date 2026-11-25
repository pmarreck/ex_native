defmodule NativeInvalidDelegate do
  defstruct [:mode]

  def main do
    [mode] = System.argv()
    IO.inspect(Enum.map(%NativeInvalidDelegate{mode: mode}, & &1))
  end
end

defimpl Enumerable, for: NativeInvalidDelegate do
  def count(_), do: {:error, __MODULE__}
  def member?(_, _), do: {:error, __MODULE__}
  def slice(_), do: {:error, __MODULE__}

  def reduce(%{mode: "range"}, state, callback), do: Enumerable.Range.reduce(1..2, state, callback)
  def reduce(_source, state, callback), do: Enumerable.List.reduce(1..3, state, callback)
end
