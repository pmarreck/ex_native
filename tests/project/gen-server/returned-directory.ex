defmodule OwnerDirectory do
  def whereis_name(OwnerDirectory), do: self()
end

defmodule AddressFactory do
  def via(provider, key), do: {:via, provider, key}
  def relay(p, k), do: via(p, k)
  def keep(address), do: address
  def fixed, do: {:via, OwnerDirectory, OwnerDirectory}
end

defmodule ReturnedAddress do
  defp resolve(value), do: IO.inspect(GenServer.whereis(value) == self())
  def run do
    IO.inspect(AddressFactory.relay(OwnerDirectory, OwnerDirectory))
    IO.inspect(AddressFactory.keep({:via, OwnerDirectory, OwnerDirectory}))
    resolve(AddressFactory.fixed())
    name = AddressFactory.relay(OwnerDirectory, OwnerDirectory)
    resolve(name)
    resolve(AddressFactory.keep({:via, OwnerDirectory, OwnerDirectory}))
  end
end
