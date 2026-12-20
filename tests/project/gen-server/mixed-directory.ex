defmodule OwnerDirectory do
  def whereis_name(OwnerDirectory), do: self()
end

defmodule SoloName do
  defp check(destination), do: IO.inspect(GenServer.whereis(destination) == self())
  defp select(flag) do
    address = if flag, do: {:via, OwnerDirectory, OwnerDirectory}, else: :missing
    check(address)
  end
  def run do
    select(false)
    select(true)
  end
end
