defmodule MissingBehaviour do
  def init(input), do: {:ok, input}
  defoverridable GenServer
end
