defmodule RegistryClient do
  def run do
    {:ok, _} = Registry.start_link(keys: :unique, name: :locations, partitions: 2)
    IO.inspect(GenServer.whereis({:via, Registry, {:locations, :counter}}))
    {:ok, _} = Registry.register(:locations, :counter, 7)
    IO.inspect(GenServer.whereis({:via, Registry, {:locations, :counter}}) == self())
    IO.inspect(Registry.whereis_name({:locations, :counter, :ignored}) == self())
    :ok = Registry.unregister(:locations, :counter)
    IO.inspect(Registry.whereis_name({:locations, :counter}))
    try do
      GenServer.whereis({:via, Registry, {:missing, :key}})
    rescue
      error in ArgumentError -> IO.puts(Exception.message(error))
    end
    {:ok, _} = Registry.start_link(keys: :duplicate, name: :many)
    try do
      Registry.whereis_name({:many, :counter})
    rescue
      error in ArgumentError -> IO.puts(Exception.message(error))
    end
  end
end
