defmodule DirectoryOwner do
  def run do
    {:ok, _} = Registry.start_link(keys: :unique, name: :unique)
    IO.inspect(Registry.register_name({:unique, :counter, 42}, self()))
    IO.inspect(Registry.register_name({:unique, :counter}, self()))
    IO.inspect(Registry.lookup(:unique, :counter) == [{self(), 42}])
    IO.inspect(Registry.unregister_name({:unique, :counter, :ignored}))
    IO.inspect(Registry.whereis_name({:unique, :counter}))
    IO.inspect(Registry.register_name({:unique, :counter}, self()))
    IO.inspect(Registry.lookup(:unique, :counter) == [{self(), nil}])
    IO.inspect(Registry.unregister_name({:unique, :counter}))
    {:ok, _} = Registry.start_link(keys: :duplicate, name: :dup)
    IO.inspect(Registry.register_name({:dup, :item}, self()))
    IO.inspect(Registry.register_name({:dup, :item, 11}, self()))
    IO.inspect(Registry.count(:dup))
    IO.inspect(Registry.unregister_name({:dup, :item}))
    IO.inspect(Registry.count(:dup))
  end
end
